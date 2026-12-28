//! Network and Bluetooth: what is connected, and the switches this computer has.
use crate::{apps, panels::wifi};
use serde::Serialize;
use tauri::AppHandle;
use windows::{
    core::Result,
    Devices::{Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice}, Enumeration::DeviceInformation, Radios::{Radio, RadioKind, RadioState}},
    Networking::Connectivity::{ConnectionProfile, NetworkConnectivityLevel, NetworkInformation},
};

/// `kind`: cable, wifi or mobile. `bars`: strength of the signal, 0 to 5.
#[derive(Clone, PartialEq, Serialize)]
pub struct Link { name: String, kind: &'static str, internet: bool, bars: u8 }

/// A missing switch is a radio this computer does not have. `hidden`: Windows wants the location allowed before it shows the networks.
#[derive(Default, Serialize)]
pub struct Net { links: Vec<Link>, wifi: Option<bool>, bluetooth: Option<bool>, devices: Vec<String>, networks: Vec<wifi::Network>, hidden: bool }

fn link(p: &ConnectionProfile) -> Result<Option<Link>> {
    let level = p.GetNetworkConnectivityLevel()?;
    if level == NetworkConnectivityLevel::None { return Ok(None) }
    let kind = if p.IsWlanConnectionProfile()? { "wifi" } else if p.IsWwanConnectionProfile()? { "mobile" } else { "cable" };
    let bars = if kind == "cable" { 0 } else { p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(0) };
    Ok(Some(Link { name: p.ProfileName()?.to_string(), kind, internet: level == NetworkConnectivityLevel::InternetAccess, bars }))
}

/// The connection Windows uses, otherwise the best one there is.
// ponytail: a VPN counts as a cable. Look at the kind of its adapter if someone misses the Wi-Fi symbol behind it.
pub fn current() -> Option<Link> {
    let main = NetworkInformation::GetInternetConnectionProfile().and_then(|p| link(&p)).ok().flatten();
    main.or_else(|| links().ok()?.into_iter().max_by_key(|l| l.internet))
}

fn links() -> Result<Vec<Link>> {
    let mut found: Vec<Link> = vec![];
    for p in NetworkInformation::GetConnectionProfiles()? {
        if let Some(l) = link(&p)?.filter(|l| !found.iter().any(|f| f.name == l.name)) { found.push(l) }
    }
    Ok(found)
}

fn radios() -> Result<Vec<(RadioKind, Radio)>> {
    Radio::GetRadiosAsync()?.join()?.into_iter().map(|r| Ok((r.Kind()?, r))).collect()
}

fn devices() -> Result<Vec<String>> {
    let mut names = vec![];
    for filter in [BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?, BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected)?] {
        for d in DeviceInformation::FindAllAsyncAqsFilter(&filter)?.join()? { names.push(d.Name()?.to_string()) }
    }
    names.retain(|n| !n.trim().is_empty());
    names.sort();
    names.dedup();
    Ok(names)
}

#[tauri::command]
pub async fn net() -> Net {
    apps::com();
    let radios = radios().unwrap_or_default();
    let state = |kind| radios.iter().find(|r| r.0 == kind).and_then(|r| r.1.State().ok()).filter(|s| *s != RadioState::Unknown).map(|s| s == RadioState::On);
    let (wifi, bluetooth) = (state(RadioKind::WiFi), state(RadioKind::Bluetooth));
    let around = if wifi == Some(true) { wifi::around() } else { None };
    Net { hidden: around == Some(Err(())), networks: around.and_then(|a| a.ok()).unwrap_or_default(), links: links().unwrap_or_default(), wifi, devices: if bluetooth == Some(true) { devices().unwrap_or_default() } else { vec![] }, bluetooth }
}

#[tauri::command]
pub async fn set_radio(app: AppHandle, kind: String, on: bool) -> std::result::Result<(), String> {
    apps::com();
    let kind = match kind.as_str() { "wifi" => RadioKind::WiFi, "bluetooth" => RadioKind::Bluetooth, _ => return Err("unknown radio".into()) };
    // Windows only lets the main thread ask for this permission.
    let _ = app.run_on_main_thread(|| { let _ = Radio::RequestAccessAsync(); });
    let run = || -> Result<()> {
        for (_, r) in radios()?.into_iter().filter(|r| r.0 == kind) { r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join()?; }
        Ok(())
    };
    run().map_err(|e| e.to_string())
}

/// Joins a Wi-Fi network. The password goes to Windows, which keeps it; Icynook does not.
#[tauri::command]
pub async fn connect(name: String, password: Option<String>) -> std::result::Result<(), String> { wifi::join(&name, password.as_deref()) }

#[tauri::command]
pub async fn disconnect() { wifi::leave() }
