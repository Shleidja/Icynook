//! The settings window, and starting with Windows.
use crate::{apps, config::{self, Pin, Theme}, dock::{self, Docks, Item}, i18n, shell};
use serde_json::{json, Map, Value};
use std::{io, mem, ptr};
use tauri::{
    window::{Effect, EffectsBuilder},
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyValueW, RegEnumKeyW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

pub const LABEL: &str = "settings";
const SIZE: (f64, f64) = (860.0, 640.0);

/// Opens the window, or brings it to front. `from`: the dock or bar the click came from.
/// On its own thread: creating a window during a click would block the page.
pub fn open(app: AppHandle, from: Option<String>, tab: &'static str) {
    std::thread::spawn(move || if let Err(e) = build(&app, from, tab) { crate::warn(format!("{}\n{e}", i18n::t("The settings do not open."))) });
}

fn build(app: &AppHandle, from: Option<String>, tab: &str) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        w.unminimize()?;
        w.show()?;
        if !tab.is_empty() { w.eval(format!("goTo('{tab}')"))? }
        return w.set_focus();
    }
    let pins = apps::taskbar_pins();
    let (theme, spot) = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        s.known = pins;
        let screen = s.screens.iter().find(|x| from.as_ref().is_some_and(|f| *f == x.label || *f == x.bar))
            .or_else(|| s.screens.iter().find(|x| (x.rect.0, x.rect.1) == (0, 0)));
        // In the middle of the screen that was clicked.
        let spot = screen.map(|x| {
            let mid = |start: i32, len: i32, size: f64| start + (len - (size * x.scale) as i32) / 2;
            PhysicalPosition::new(mid(x.rect.0, x.rect.2, SIZE.0), mid(x.rect.1, x.rect.3, SIZE.1))
        });
        (s.cfg.theme, spot)
    };
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(format!("settings.html#{tab}").into()))
        .title(i18n::t("Icynook settings")).inner_size(SIZE.0, SIZE.1).min_inner_size(700.0, 480.0).visible(false)
        // As for the docks, no surface of its own behind the page: after a resize, Windows left a white rectangle of it there.
        .no_redirection_bitmap(true)
        .transparent(true).effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
        .theme(Some(window_theme(theme)))
        .disable_drag_drop_handler() // otherwise the page cannot move the icons
        .build()?;
    let h = app.clone();
    win.on_window_event(move |e| if let WindowEvent::Destroyed = e {
        {
            let docks = h.state::<Docks>();
            let mut s = docks.get();
            s.edited.clear();
            s.known.clear();
            s.sent.remove(LABEL);
            s.items.remove(LABEL);
        }
        dock::refresh(&h);
    });
    if let Some(p) = spot { win.set_position(p)? }
    win.show()?;
    win.set_focus()
}

pub fn window_theme(t: Theme) -> tauri::Theme {
    if t == Theme::Dark { tauri::Theme::Dark } else { tauri::Theme::Light }
}

/// Keeps the window up to date, if open.
pub fn push(app: &AppHandle) {
    let Some(win) = app.get_webview_window(LABEL) else { return };
    let json = {
        let docks = app.state::<Docks>();
        let mut guard = docks.get();
        let s = &mut *guard;
        // What can be kept in a dock: what is already there, the taskbar, and what is open.
        let open = s.items.iter().filter(|(k, _)| *k != LABEL).flat_map(|(_, l)| l).filter(|i| i.kind == "app")
            .map(|i| Pin { name: i.name.clone(), launch: i.launch.clone(), exe: i.key.clone() });
        for p in s.cfg.screens.values().chain(Some(&s.cfg.shared)).flat_map(|d| d.pins.clone()).chain(open) {
            if !s.known.iter().any(|k| k.exe == p.exe) { s.known.push(p) }
        }
        let mut places: Vec<String> = FOLDERS.map(str::to_owned).into();
        places.extend(s.cfg.screens.values().chain(Some(&s.cfg.shared)).flat_map(|d| d.folders.clone()));
        places.sort();
        places.dedup();
        let folders = places.into_iter().map(|f| { let name = s.names.entry(f.clone()).or_insert_with(|| apps::folder_name(&f)).clone(); Item::place(&f, name, "folder") }).collect::<Vec<_>>();
        // Those two have their own place, and their icon in the drawing of the dock.
        let own = [Item::place(dock::EXPLORER, i18n::t("File Explorer"), "explorer"), Item::place(dock::TRASH, i18n::t("Recycle Bin"), "trash")];
        let list: Vec<Item> = s.known.iter().filter(|p| !p.exe.eq_ignore_ascii_case(dock::EXPLORER)).map(Item::from).chain(folders).chain(own).collect();
        let candidates = json!(list);
        // Those of the start menu, offered since, can still be chosen.
        let before = s.items.insert(LABEL.into(), list);
        s.offer(LABEL, before.into_iter().flatten());
        let screens: Vec<Value> = s.screens.iter().map(|x| {
            let main = (x.rect.0, x.rect.1) == (0, 0);
            json!({ "id": x.id, "name": x.name(), "main": main, "detail": format!("{} × {}", x.rect.2, x.rect.3) })
        }).collect();
        let docks: Map<String, Value> = s.screens.iter().map(|x| {
            let (mut v, kept) = (json!(s.cfg.dock(&x.id)), s.cfg.apps(&x.id));
            // Chosen on the icons of the dock only, and no part of a preset.
            if let Some(o) = v.as_object_mut() { o.remove("hide_over"); }
            v["folders"] = json!(kept.folders);
            (v["explorer"], v["trash"]) = (kept.explorer.into(), kept.trash.into());
            // File Explorer has its own switch: a pin of it, as taken from the taskbar, is no second icon.
            v["pins"] = kept.pins.iter().filter(|p| !p.exe.eq_ignore_ascii_case(dock::EXPLORER)).map(|p| p.exe.as_str()).collect();
            // Open without being kept: on the dock too, so on its drawing.
            v["open"] = s.items.get(&x.label).into_iter().flatten().filter(|i| i.kind == "app" && !i.pinned).map(|i| i.key.as_str()).collect();
            v["running"] = s.items.get(&x.label).into_iter().flatten().filter(|i| i.kind == "app" && i.count > 0).map(|i| i.key.as_str()).collect();
            (x.id.clone(), v)
        }).collect();
        let json = json!({
            "mode": shell::is_active(), "startup": at_startup(), "same_apps": s.cfg.same_apps, "all_windows": s.cfg.all_windows,
            "look": dock::look(&s.cfg), "language": s.cfg.language, "desktop_icons": s.cfg.desktop_icons, "updates": s.cfg.updates, "search_key": s.cfg.search_key, "windows_key": s.cfg.windows_key, "emergency_key": s.cfg.emergency_key, "start_all": s.cfg.start_all, "came_from": s.cfg.came_from, "presets": s.cfg.presets, "welcomed": s.cfg.welcomed, "update": s.update, "version": app.package_info().version.to_string(), "test": crate::update::TEST,
            "screens": screens, "docks": docks, "candidates": candidates,
        }).to_string();
        if s.sent.get(LABEL) == Some(&json) { return }
        s.sent.insert(LABEL.into(), json.clone());
        json
    };
    let _ = win.eval(format!("window.setState && setState({json})"));
}

fn known_screen(app: &AppHandle, id: &str) -> Result<(), String> {
    app.state::<Docks>().get().screens.iter().any(|x| x.id == id).then_some(()).ok_or_else(|| i18n::t("unknown screen"))
}

/// Changes settings: those of a screen, of every screen for `*`, or of the whole application without `screen`.
#[tauri::command]
pub fn set_options(app: AppHandle, screen: Option<String>, values: Map<String, Value>) -> Result<(), String> {
    let every: Vec<String> = app.state::<Docks>().get().screens.iter().map(|x| x.id.clone()).collect();
    if let Some(id) = screen.as_ref().filter(|s| *s != "*") { known_screen(&app, id)? }
    dock::update(&app, |c| {
        match &screen {
            // They go with the applications and the folders: the same on every dock when these are.
            Some(_) if c.same_apps && values.keys().all(|k| k == "explorer" || k == "trash") => c.shared = config::patched(&c.shared, &values)?,
            Some(id) if id == "*" => {
                for x in &every { c.keep(x) }
                for d in c.all_mut() { *d = config::patched(d, &values)?; d.sanitize() }
            }
            Some(id) => { let d = c.dock_mut(id); *d = config::patched(d, &values)?; d.sanitize() }
            None => { *c = config::patched(c, &values)?; c.sanitize() }
        }
        Ok(())
    })
}

/// The applications kept in a dock, in order. The page can only choose among those it was given.
#[tauri::command]
pub fn set_pins(app: AppHandle, screen: String, keys: Vec<String>) -> Result<(), String> {
    known_screen(&app, &screen)?;
    // Those of this dock first: another shortcut may open the same application differently.
    let known: Vec<Pin> = { let d = app.state::<Docks>(); let s = d.get(); s.cfg.apps(&screen).pins.iter().chain(&s.known).cloned().collect() };
    let pins = keys.iter().map(|c| known.iter().find(|p| p.exe == *c).cloned()).collect::<Option<Vec<_>>>().ok_or_else(|| i18n::t("unknown application"))?;
    dock::update(&app, |c| { c.apps_mut(&screen).pins = pins; Ok(()) })
}

/// The order of the icons of a dock, as its drawing in the settings shows it.
#[tauri::command]
pub fn set_layout(app: AppHandle, screen: String, keys: Vec<String>) -> Result<(), String> {
    known_screen(&app, &screen)?;
    dock::update(&app, |c| { dock::rearrange(c, &screen, keys); c.sanitize(); Ok(()) })
}

/// Takes over the applications pinned in Windows, in their order. The other ones of the dock stay, after them.
/// Returns how many Windows has.
#[tauri::command]
pub async fn take_pins(app: AppHandle, screen: String) -> Result<usize, String> {
    known_screen(&app, &screen)?;
    let pins = apps::taskbar_pins();
    // File Explorer has its own place in the dock.
    let n = pins.iter().filter(|p| !p.exe.eq_ignore_ascii_case(dock::EXPLORER)).count();
    if !pins.is_empty() { dock::update(&app, |c| { let d = c.apps_mut(&screen); d.pins = apps::merged(pins, std::mem::take(&mut d.pins)); Ok(()) })? }
    Ok(n)
}

/// The folders on the right of the dock, in order. A new one comes from the page's list or from the Windows picker.
#[tauri::command]
pub fn set_folders(app: AppHandle, screen: String, list: Vec<String>) -> Result<(), String> {
    known_screen(&app, &screen)?;
    // The page offers the folders of every dock.
    let now: Vec<String> = { let d = app.state::<Docks>(); let s = d.get(); s.cfg.screens.values().chain(Some(&s.cfg.shared)).flat_map(|d| d.folders.clone()).collect() };
    if list.iter().any(|f| !FOLDERS.contains(&f.as_str()) && !now.contains(f)) { return Err(i18n::t("unknown folder")) }
    dock::update(&app, |c| { c.apps_mut(&screen).folders = list; c.sanitize(); Ok(()) })
}

const FOLDERS: [&str; 7] = ["shell:Desktop", "shell:Personal", "shell:Downloads", "shell:My Pictures", "shell:My Music", "shell:My Video", "shell:MyComputerFolder"];

#[tauri::command]
pub async fn add_folder(app: AppHandle, screens: Vec<String>) -> Result<(), String> {
    for x in &screens { known_screen(&app, x)? }
    let Some(f) = std::thread::spawn(apps::pick_folder).join().ok().flatten() else { return Ok(()) };
    dock::update(&app, |c| { for x in &screens { let d = &mut c.apps_mut(x).folders; if !d.contains(&f) { d.push(f.clone()) } } c.sanitize(); Ok(()) })
}

/// Changes the settings of Icy.
#[tauri::command]
pub fn set_icy(app: AppHandle, values: Map<String, Value>) -> Result<(), String> {
    dock::update(&app, |c| { c.icy = config::patched(&c.icy, &values)?; Ok(()) })
}

/// Outlines the docks being set up.
#[tauri::command]
pub fn highlight(app: AppHandle, screens: Vec<String>) {
    app.state::<Docks>().get().edited = screens;
    dock::refresh(&app);
}

#[tauri::command]
pub fn toggle_mode(app: AppHandle) { crate::toggle(app) }

#[tauri::command]
pub fn set_startup(app: AppHandle, on: bool) -> Result<(), String> {
    write_startup(on).map_err(|e| e.to_string())?;
    dock::update(&app, |c| { c.startup = on; Ok(()) })
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager records that it disabled an application at startup.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "Icynook";

fn command() -> io::Result<String> { Ok(format!("\"{}\"", std::env::current_exe()?.display())) }

pub fn read(key: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
    let mut len = 0;
    let ask = |to, len: &mut u32| unsafe { RegGetValueW(HKEY_CURRENT_USER, shell::wide(key).as_ptr(), shell::wide(name).as_ptr(), kind, ptr::null_mut(), to, len) == 0 };
    if !ask(ptr::null_mut(), &mut len) { return None }
    let mut buf = vec![0u8; len as usize];
    if !ask(buf.as_mut_ptr() as _, &mut len) { return None }
    buf.truncate(len as usize);
    Some(buf)
}

pub const TEXT: u32 = RRF_RT_REG_SZ;
pub const BINARY: u32 = RRF_RT_REG_BINARY;

/// Names of the keys inside this one, in the settings of the user.
pub fn subkeys(key: &str) -> Vec<String> {
    let (mut k, mut names, mut buf) = (ptr::null_mut(), vec![], [0u16; 256]);
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, shell::wide(key).as_ptr(), 0, KEY_READ, &mut k) != 0 { return names }
        while RegEnumKeyW(k, names.len() as u32, buf.as_mut_ptr(), 256) == 0 { names.push(String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)])) }
        RegCloseKey(k);
    }
    names
}

/// True if Windows will indeed start this very copy of the application.
fn at_startup() -> bool {
    let bytes = |s: String| shell::wide(&s).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let blocked = read(APPROVED, NAME, RRF_RT_REG_BINARY).is_some_and(|v| v.first().is_some_and(|b| b & 1 == 1));
    !blocked && command().is_ok_and(|c| read(RUN, NAME, RRF_RT_REG_SZ) == Some(bytes(c)))
}

pub fn has_startup(name: &str) -> bool { read(RUN, name, RRF_RT_REG_SZ).is_some() }

/// A reinstall removes the start with Windows: put it back if it was wanted.
/// Only for the installed copy, not for a trial run from elsewhere.
pub fn startup_as_wanted(app: &AppHandle) {
    if !std::env::current_exe().is_ok_and(|e| e.with_file_name("uninstall.exe").exists()) { return }
    let on = has_startup(NAME);
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    if on && !s.cfg.startup { s.cfg.startup = true; let _ = s.cfg.save(); }
    if !on && s.cfg.startup { let _ = write_startup(true); }
}

pub fn write_startup(on: bool) -> io::Result<()> {
    let name = shell::wide(NAME);
    let delete = |key: &str| unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, shell::wide(key).as_ptr(), name.as_ptr()) };
    delete(APPROVED); // absent most of the time
    let r = if on {
        let c = shell::wide(&command()?);
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, shell::wide(RUN).as_ptr(), name.as_ptr(), REG_SZ, c.as_ptr() as _, mem::size_of_val(&c[..]) as u32) }
    } else {
        delete(RUN)
    };
    if r == 0 || (!on && r == 2) { Ok(()) } else { Err(io::Error::from_raw_os_error(r as i32)) }
}

/// Keeps settings under a name. Only values the settings accept.
#[tauri::command]
pub fn save_preset(app: AppHandle, name: String, preset: config::Preset) -> Result<(), String> {
    let name: String = name.trim().chars().take(40).collect();
    if name.is_empty() { return Err(i18n::t("a name is needed")) }
    config::patched(&config::DockCfg::default(), &preset.dock)?;
    config::patched(&config::Config::default(), &preset.look)?;
    dock::update(&app, |c| {
        if c.presets.len() >= 20 && !c.presets.contains_key(&name) { return Err(i18n::t("20 presets at most: delete one first")) }
        c.presets.insert(name, preset);
        Ok(())
    })
}

#[tauri::command]
pub fn delete_preset(app: AppHandle, name: String) -> Result<(), String> {
    dock::update(&app, |c| { c.presets.remove(&name); Ok(()) })
}
