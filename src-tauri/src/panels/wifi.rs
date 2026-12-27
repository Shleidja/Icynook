//! The Wi-Fi networks around: which ones, and joining or leaving one.
use crate::i18n;
use serde::Serialize;
use std::{mem, ptr, slice, sync::Mutex, time::{Duration, Instant}};
use windows::{
    core::{GUID, HSTRING, PCWSTR},
    Win32::{Foundation::{ERROR_ACCESS_DENIED, HANDLE}, NetworkManagement::WiFi::*},
};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Network {
    name: String,
    /// 0 to 100.
    signal: u32,
    connected: bool,
    /// Windows already has its password.
    known: bool,
    secure: bool,
    /// Company networks ask for more than a password: they are left to Windows.
    simple: bool,
    #[serde(skip)]
    profile: String,
    #[serde(skip)]
    ssid: Vec<u8>,
    #[serde(skip)]
    security: Option<(&'static str, &'static str)>,
}

/// Memory Windows lends for an answer.
struct Lent<T>(*mut T);
impl<T> Drop for Lent<T> { fn drop(&mut self) { unsafe { WlanFreeMemory(self.0 as _) } } }

struct Card { handle: HANDLE, id: GUID }
impl Drop for Card { fn drop(&mut self) { unsafe { WlanCloseHandle(self.handle, None) }; } }

fn text(buf: &[u16]) -> String { String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]) }

/// The authentication and the cipher, as a profile names them. Nothing for what we leave to Windows.
fn security(auth: DOT11_AUTH_ALGORITHM, cipher: DOT11_CIPHER_ALGORITHM, secure: bool) -> Option<(&'static str, &'static str)> {
    match auth {
        DOT11_AUTH_ALGO_80211_OPEN if !secure => Some(("open", "none")),
        DOT11_AUTH_ALGO_OWE => Some(("OWE", "AES")),
        DOT11_AUTH_ALGO_WPA_PSK => Some(("WPAPSK", if cipher == DOT11_CIPHER_ALGO_TKIP { "TKIP" } else { "AES" })),
        DOT11_AUTH_ALGO_RSNA_PSK => Some(("WPA2PSK", if cipher == DOT11_CIPHER_ALGO_TKIP { "TKIP" } else { "AES" })),
        DOT11_AUTH_ALGO_WPA3_SAE => Some(("WPA3SAE", "AES")),
        _ => None,
    }
}

impl Card {
    /// The first Wi-Fi card. Nothing without one.
    // ponytail: one card; a choice if someone has two
    fn first() -> Option<Self> {
        let (mut version, mut handle, mut list) = (0, HANDLE::default(), ptr::null_mut());
        unsafe {
            if WlanOpenHandle(2, None, &mut version, &mut handle) != 0 { return None }
            let mut card = Self { handle, id: GUID::zeroed() };
            if WlanEnumInterfaces(handle, None, &mut list) != 0 { return None }
            let list = Lent(list);
            if (*list.0).dwNumberOfItems == 0 { return None }
            card.id = (*list.0).InterfaceInfo[0].InterfaceGuid;
            Some(card)
        }
    }

    /// Strongest first, the current one before all. The error is the one of Windows.
    fn networks(&self) -> Result<Vec<Network>, u32> {
        let mut list = ptr::null_mut();
        let r = unsafe { WlanGetAvailableNetworkList(self.handle, &self.id, 0, None, &mut list) };
        if r != 0 { return Err(r) }
        let list = Lent(list);
        let all = unsafe { slice::from_raw_parts(ptr::addr_of!((*list.0).Network) as *const WLAN_AVAILABLE_NETWORK, (*list.0).dwNumberOfItems as usize) };
        Ok(tidy(all.iter().map(|n| {
            let ssid = n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)].to_vec();
            let security = security(n.dot11DefaultAuthAlgorithm, n.dot11DefaultCipherAlgorithm, n.bSecurityEnabled.as_bool());
            Network {
                name: String::from_utf8_lossy(&ssid).into_owned(), signal: n.wlanSignalQuality, connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                known: n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0, secure: n.bSecurityEnabled.as_bool(), simple: security.is_some(), profile: text(&n.strProfileName), ssid, security,
            }
        }).collect()))
    }

    /// The profile in use, once connected.
    fn current(&self) -> Option<String> {
        let (mut size, mut data) = (0, ptr::null_mut());
        if unsafe { WlanQueryInterface(self.handle, &self.id, wlan_intf_opcode_current_connection, None, &mut size, &mut data, None) } != 0 { return None }
        let data = Lent(data as *mut WLAN_CONNECTION_ATTRIBUTES);
        let c = unsafe { ptr::read_unaligned(data.0) };
        (c.isState == wlan_interface_state_connected).then(|| text(&c.strProfileName))
    }

    fn idle(&self) -> bool {
        let mut list = ptr::null_mut();
        if unsafe { WlanEnumInterfaces(self.handle, None, &mut list) } != 0 { return true }
        let list = Lent(list);
        unsafe { (*list.0).dwNumberOfItems == 0 || (*list.0).InterfaceInfo[0].isState == wlan_interface_state_disconnected }
    }
}

/// One line per name: Windows gives a network it knows twice.
fn tidy(all: Vec<Network>) -> Vec<Network> {
    let mut list: Vec<Network> = vec![];
    for n in all.into_iter().filter(|n| !n.ssid.iter().all(|&c| c == 0)) {
        match list.iter_mut().find(|l| l.ssid == n.ssid) {
            Some(l) if (n.connected, n.known, n.signal) > (l.connected, l.known, l.signal) => *l = n,
            Some(_) => {}
            None => list.push(n),
        }
    }
    list.sort_by_key(|n| std::cmp::Reverse((n.connected, n.signal)));
    list
}

/// The networks around, or `Err` when Windows hides them until the location is allowed. Looks for new ones now and then.
pub fn around() -> Option<Result<Vec<Network>, ()>> {
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    let card = Card::first()?;
    let mut last = LOOKED.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_none_or(|t| t.elapsed() > Duration::from_secs(15)) {
        *last = Some(Instant::now());
        unsafe { WlanScan(card.handle, &card.id, None, None, None) };
    }
    Some(match card.networks() { Ok(l) => Ok(l), Err(e) if e == ERROR_ACCESS_DENIED.0 => Err(()), Err(_) => Ok(vec![]) })
}

fn escaped(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;") }

/// What Windows remembers of a network.
fn profile(n: &Network, (auth, cipher): (&str, &str), password: &str) -> String {
    let hex: String = n.ssid.iter().map(|b| format!("{b:02X}")).collect();
    let key = if password.is_empty() { String::new() } else { format!("<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", escaped(password)) };
    let name = escaped(&n.name);
    format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{name}</name><SSIDConfig><SSID><hex>{hex}</hex><name>{name}</name></SSID></SSIDConfig>\
        <connectionType>ESS</connectionType><connectionMode>auto</connectionMode><MSM><security><authEncryption><authentication>{auth}</authentication><encryption>{cipher}</encryption><useOneX>false</useOneX></authEncryption>{key}</security></MSM></WLANProfile>")
}

/// Joins a network and waits for the outcome. A password that does not work is not kept.
pub fn join(name: &str, password: Option<&str>) -> Result<(), String> {
    let failed = || i18n::t("Could not connect");
    let card = Card::first().ok_or_else(failed)?;
    let n = card.networks().map_err(|_| failed())?.into_iter().find(|n| n.name == name).ok_or_else(|| i18n::t("This network is out of reach"))?;
    let own = !n.known || password.is_some();
    let used = if own { n.name.clone() } else { n.profile.clone() };
    let wide = HSTRING::from(used.as_str());
    if own {
        let with = n.security.ok_or_else(failed)?;
        let password = password.unwrap_or("");
        if n.secure && with.0 != "OWE" && !(8..=63).contains(&password.len()) { return Err(i18n::t("A Wi-Fi password has 8 to 63 characters")) }
        let mut reason = 0;
        if unsafe { WlanSetProfile(card.handle, &card.id, 0, &HSTRING::from(profile(&n, with, password)), PCWSTR::null(), true, None, &mut reason) } != 0 { return Err(failed()) }
    }
    let p = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: wlan_connection_mode_profile, strProfile: PCWSTR(wide.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..unsafe { mem::zeroed() } };
    let start = Instant::now();
    if unsafe { WlanConnect(card.handle, &card.id, &p, None) } == 0 {
        while start.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(250));
            if card.current().as_deref() == Some(&used) { return Ok(()) }
            // The card rests again after having tried.
            if start.elapsed() > Duration::from_secs(4) && card.idle() { break }
        }
    }
    if own && !n.known { unsafe { WlanDeleteProfile(card.handle, &card.id, &wide, None) }; }
    Err(if n.secure { i18n::t("Could not connect. Is the password right?") } else { failed() })
}

pub fn leave() { if let Some(c) = Card::first() { unsafe { WlanDisconnect(c.handle, &c.id, None) }; } }

pub fn check_rules() {
    let n = |name: &str, signal, connected, known| Network { name: name.into(), signal, connected, known, secure: true, simple: true, profile: String::new(), ssid: name.into(), security: None };
    let names: Vec<_> = tidy(vec![n("a", 90, false, false), n("b", 40, false, true), n("b", 80, false, false), n("", 99, false, false), n("c", 10, true, true)]).into_iter().map(|n| (n.name, n.known)).collect();
    assert_eq!(names, [("c".into(), true), ("a".into(), false), ("b".into(), true)]);
    let p = profile(&n("a&b", 1, false, false), ("WPA2PSK", "AES"), "<secret>");
    assert!(p.contains("<name>a&amp;b</name>") && p.contains("<hex>612662</hex>") && p.contains("<keyMaterial>&lt;secret&gt;</keyMaterial>"));
    assert!(security(DOT11_AUTH_ALGO_80211_OPEN, DOT11_CIPHER_ALGO_WEP, true).is_none());
}
