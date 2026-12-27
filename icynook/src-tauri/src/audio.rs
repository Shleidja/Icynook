//! Sound: every output, its applications, their volume, and which output each one uses.
use crate::{apps, dock::{Docks, Item}};
use serde::Serialize;
use std::{collections::HashMap, ffi::c_void, mem::transmute};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::{
    core::{Interface, Result, GUID, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Devices::FunctionDiscovery::{PKEY_DeviceInterface_FriendlyName, PKEY_Device_DeviceDesc},
        Media::Audio::{
            eConsole, eMultimedia, eRender, AudioSessionStateExpired, Endpoints::IAudioEndpointVolume, IAudioSessionControl2, IAudioSessionManager2,
            IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE, ERole,
        },
        System::{Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ}, WinRT::RoGetActivationFactory},
        Foundation::PROPERTYKEY,
    },
};

/// Key of the Windows sounds, which belong to no application.
const SYSTEM: &str = "system";

#[derive(Serialize)]
pub struct Sound { key: String, name: String, volume: u32, muted: bool }

#[derive(Serialize)]
pub struct Output { id: String, name: String, detail: String, main: bool, volume: u32, muted: bool, apps: Vec<Sound> }

fn devices() -> Result<IMMDeviceEnumerator> { unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } }

fn id_of(d: &IMMDevice) -> Result<String> { unsafe { apps::take(d.GetId()?).ok_or_else(windows::core::Error::empty) } }

fn text(d: &IMMDevice, key: &PROPERTYKEY) -> String {
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(key)) }.map(|v| v.to_string()).unwrap_or_default()
}

/// The sessions of an output, with their application and process.
fn sessions(d: &IMMDevice) -> Result<Vec<(String, u32, ISimpleAudioVolume)>> {
    unsafe {
        let all = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        let mut found = vec![];
        for i in 0..all.GetCount()? {
            let Ok(s) = all.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if s.GetState()? == AudioSessionStateExpired { continue }
            // S_FALSE for an application session.
            let system = s.IsSystemSoundsSession() == HRESULT(0);
            let pid = s.GetProcessId().unwrap_or(0);
            let Some(app) = (if system { Some(SYSTEM.into()) } else { apps::app_of(pid) }) else { continue };
            found.push((app, pid, s.cast()?));
        }
        Ok(found)
    }
}

fn percent(v: f32) -> u32 { (v * 100.0).round() as u32 }

fn read(names: &mut HashMap<String, String>) -> Result<Vec<Output>> {
    unsafe {
        let all = devices()?;
        let main = all.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id_of(&d)).unwrap_or_default();
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut outputs = vec![];
        for i in 0..list.GetCount()? {
            let d = list.Item(i)?;
            let (id, v) = (id_of(&d)?, d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?);
            let mut apps: Vec<Sound> = vec![];
            for (key, _, s) in sessions(&d).unwrap_or_default() {
                if apps.iter().any(|a| a.key == key) { continue }
                let name = if key == SYSTEM { String::new() } else { names.entry(key.clone()).or_insert_with(|| apps::name_of(&apps::stable_exe(&key))).clone() };
                apps.push(Sound { key, name, volume: percent(s.GetMasterVolume()?), muted: s.GetMute()?.as_bool() });
            }
            apps.sort_by_key(|a| (a.key == SYSTEM, a.name.to_lowercase()));
            outputs.push(Output {
                name: text(&d, &PKEY_Device_DeviceDesc), detail: text(&d, &PKEY_DeviceInterface_FriendlyName), main: id == main,
                volume: percent(v.GetMasterVolumeLevelScalar()?), muted: v.GetMute()?.as_bool(), id, apps,
            });
        }
        outputs.sort_by_key(|o| (!o.main, o.name.to_lowercase()));
        Ok(outputs)
    }
}

/// What the sound panel shows. The page may then ask for the icons of these applications, and only these.
#[tauri::command]
pub async fn sound(app: AppHandle, win: WebviewWindow) -> std::result::Result<Vec<Output>, String> {
    apps::com();
    let docks = app.state::<Docks>();
    // Names are read without holding the lock: a large program takes time.
    let mut names = docks.get().names.clone();
    let outputs = read(&mut names).map_err(|e| e.to_string())?;
    let mut s = docks.get();
    s.items.insert(win.label().into(), outputs.iter().flat_map(|o| &o.apps).filter(|a| a.key != SYSTEM).map(|a| Item::place(&a.key, a.name.clone(), "app")).collect());
    s.names = names;
    Ok(outputs)
}

fn device(id: &str) -> Result<IMMDevice> { unsafe { devices()?.GetDevice(&HSTRING::from(id)) } }

/// Volume, 0 to 100, or mute: of an output, or of one of its applications.
#[tauri::command]
pub async fn set_sound(output: Option<String>, key: Option<String>, volume: Option<u32>, muted: Option<bool>) -> std::result::Result<(), String> {
    apps::com();
    let run = || -> Result<()> {
        unsafe {
            let d = match &output { Some(id) => device(id)?, None => devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
            let level = volume.map(|v| v.min(100) as f32 / 100.0);
            match &key {
                None => {
                    let v = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
                    if let Some(l) = level { v.SetMasterVolumeLevelScalar(l, std::ptr::null())? }
                    if let Some(m) = muted { v.SetMute(m, std::ptr::null())? }
                }
                Some(k) => for (_, _, s) in sessions(&d)?.iter().filter(|s| s.0 == *k) {
                    if let Some(l) = level { s.SetMasterVolume(l, std::ptr::null())? }
                    if let Some(m) = muted { s.SetMute(m, std::ptr::null())? }
                },
            }
            Ok(())
        }
    };
    run().map_err(|e| e.to_string())
}

/// The n-th function of a COM object. Windows has no public interface for the default output:
/// these two are the ones EarTrumpet uses, checked against its source.
unsafe fn slot(object: *mut c_void, n: usize) -> *const c_void { unsafe { *(*(object as *const *const *const c_void)).add(n) } }

/// Sends an application, or everything without `key`, to an output.
#[tauri::command]
pub async fn use_output(output: String, key: Option<String>) -> std::result::Result<(), String> {
    apps::com();
    let run = || -> Result<()> {
        let id = id_of(&device(&output)?)?; // only an output that exists
        match key {
            None => set_default(&id),
            Some(key) => {
                let all = unsafe { devices()?.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)? };
                let mut pids = vec![];
                for i in 0..unsafe { all.GetCount()? } {
                    pids.extend(sessions(&unsafe { all.Item(i)? }).unwrap_or_default().into_iter().filter(|s| s.0 == key && key != SYSTEM).map(|s| s.1));
                }
                pids.sort();
                pids.dedup();
                let main = unsafe { devices()?.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id_of(&d)) }.unwrap_or_default();
                // The default output is not written down: the application then follows it when it changes.
                pids.into_iter().try_for_each(|p| set_app(p, if id == main { "" } else { &id }))
            }
        }
    };
    run().map_err(|e| e.to_string())
}

fn set_default(id: &str) -> Result<()> {
    const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    unsafe {
        let unknown: windows::core::IUnknown = CoCreateInstance(&CLIENT, None, CLSCTX_ALL)?;
        let mut p = std::ptr::null_mut();
        unknown.query(&POLICY, &mut p).ok()?;
        let policy = windows::core::IUnknown::from_raw(p); // released at the end
        let set: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT = transmute(slot(policy.as_raw(), 13));
        let id = HSTRING::from(id);
        for role in [eConsole, eMultimedia] { set(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok()? }
        Ok(())
    }
}

/// `id` empty: back to the default output.
fn set_app(pid: u32, id: &str) -> Result<()> {
    unsafe {
        let factory = policy_factory()?;
        let set: unsafe extern "system" fn(*mut c_void, u32, i32, i32, *mut c_void) -> HRESULT = transmute(slot(factory.as_raw(), 25));
        let full = if id.is_empty() { HSTRING::new() } else { HSTRING::from(format!(r"\\?\SWD#MMDEVAPI#{id}#{{e6327cad-dcec-4949-ae8a-991e976a79d2}}")) };
        for role in [eMultimedia, eConsole] { set(factory.as_raw(), pid, eRender.0, role.0, *(&full as *const HSTRING as *const *mut c_void)).ok()? }
        Ok(())
    }
}

/// Since Windows 11 and Windows 10 21H2.
fn policy_factory() -> Result<windows::core::IInspectable> {
    const FACTORY: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
    unsafe {
        let any: windows::core::IInspectable = RoGetActivationFactory(&HSTRING::from("Windows.Media.Internal.AudioPolicyConfig"))?;
        let mut p = std::ptr::null_mut();
        any.query(&FACTORY, &mut p).ok()?;
        Ok(windows::core::IInspectable::from_raw(p))
    }
}
