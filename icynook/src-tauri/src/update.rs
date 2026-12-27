//! Mises à jour : cherche la dernière version sur GitHub, vérifie sa signature, puis lance son installateur.
use crate::{config::MisesAJour, dock::{self, Docks}, settings, shell};
use minisign_verify::{PublicKey, Signature};
use serde::Serialize;
use serde_json::Value;
use std::{
    io::{Error, Result, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::Duration,
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};

const REPO: &str = "https://api.github.com/repos/Shleidja/Icynook";
/// Seul ce qui est signé avec la clé privée correspondante, gardée hors du dépôt, peut être installé.
const KEY: &str = "RWSe2qZ42izUkt87PZyYxr3XTqj1HGNi7o3r9vR+NbD+iRp2Cpm5jIL9";
const NO_WINDOW: u32 = 0x0800_0000;

/// Les notes de toutes les versions, celle-ci comprise.
pub const NOTES: &str = include_str!("../../../CHANGELOG.md");

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found { pub version: String, notes: String, #[serde(skip)] setup: String, #[serde(skip)] sig: String }

/// Ce que montrent les réglages. `etat` : vide, cherche, jour, telecharge ou erreur.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Update { pub dispo: Option<Found>, etat: &'static str, erreur: String }

fn number(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let r = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(r)
}

fn newer(v: &str, than: &str) -> bool { number(v).zip(number(than)).is_some_and(|(a, b)| a > b) }

/// curl est livré avec Windows. Le jeton passe par l'entrée standard : il n'apparaît pas dans la liste des programmes.
fn curl(url: &str, accept: &str, token: Option<&str>) -> Result<Vec<u8>> {
    let exe = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe");
    let mut c = Command::new(exe)
        .args(["-qsSfL", "--proto", "=https", "--connect-timeout", "15", "--max-time", "600", "--max-filesize", "100000000", "-H", accept, "-K", "-", url])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW).spawn()?;
    if let (Some(mut i), Some(t)) = (c.stdin.take(), token) { writeln!(i, "header = \"Authorization: Bearer {t}\"")?; }
    let out = c.wait_with_output()?;
    if out.status.success() { Ok(out.stdout) } else { Err(Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned())) }
}

/// Dépôt privé : on demande son accès à GitHub CLI, s'il est installé et connecté. Rien n'est enregistré.
fn token() -> Option<String> {
    let out = Command::new("gh").args(["auth", "token"]).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).output().ok()?;
    let t = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(t)
}

fn get(url: &str, accept: &str) -> Result<Vec<u8>> {
    curl(url, accept, None).or_else(|e| match token() { Some(t) => curl(url, accept, Some(&t)), None => Err(e) })
}

fn setup_name(version: &str) -> String { format!("Icynook_{version}_x64-setup.exe") }

/// La dernière version, si elle est plus récente que `now` et complète.
fn read_release(json: &[u8], now: &str) -> Result<Option<Found>> {
    let v: Value = serde_json::from_slice(json)?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_owned();
    if !newer(&version, now) { return Ok(None) }
    let link = |name: String| v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == *name)
        .and_then(|a| a["url"].as_str()).filter(|u| u.starts_with("https://api.github.com/repos/") && u.contains("/releases/assets/")).map(str::to_owned);
    let (setup, sig) = (link(setup_name(&version)), link(setup_name(&version) + ".minisig"));
    // Le dépôt a pu changer de nom : GitHub redirige, mais ses adresses portent le nouveau. La signature fait foi.
    // Une version en cours d'envoi n'a pas encore tous ses fichiers : on la verra au prochain passage.
    let (Some(setup), Some(sig)) = (setup, sig) else { return Ok(None) };
    Ok(Some(Found { version, notes: v["body"].as_str().unwrap_or("").into(), setup, sig }))
}

/// La signature porte aussi le nom du fichier : une ancienne version ne peut pas se faire passer pour une nouvelle.
fn verify(setup: &[u8], sig: &str, version: &str) -> Result<()> {
    let bad = |_| Error::other("signature refusée : rien n'a été installé");
    let sig = Signature::decode(sig).map_err(bad)?;
    PublicKey::from_base64(KEY).and_then(|k| k.verify(setup, &sig, false)).map_err(bad)?;
    if sig.trusted_comment().ends_with(&format!("file:{}", setup_name(version))) { Ok(()) } else { Err(Error::other("ce fichier n'est pas celui de la version annoncée")) }
}

fn set(app: &AppHandle, change: impl FnOnce(&mut Update)) {
    change(&mut app.state::<Docks>().get().maj);
    if shell::is_active() { dock::refresh(app) } else { settings::push(app) }
}

fn fail(app: &AppHandle, e: Error) { set(app, |m| { m.etat = "erreur"; m.erreur = e.to_string() }) }

/// Une seule recherche ou installation à la fois.
fn begin(app: &AppHandle, state: &'static str) -> bool {
    if matches!(app.state::<Docks>().get().maj.etat, "cherche" | "telecharge") { return false }
    set(app, |m| { m.etat = state; m.erreur.clear() });
    true
}

fn check(app: &AppHandle) {
    if !begin(app, "cherche") { return }
    let now = app.package_info().version.to_string();
    match get(&format!("{REPO}/releases/latest"), "Accept: application/vnd.github+json").and_then(|b| read_release(&b, &now)) {
        Ok(f) => set(app, |m| { m.etat = if f.is_some() { "" } else { "jour" }; m.dispo = f }),
        Err(e) => fail(app, e),
    }
}

/// L'installateur demande lui-même à Icynook de quitter, puis le relance.
fn install(app: &AppHandle) {
    let Some(f) = app.state::<Docks>().get().maj.dispo.clone() else { return };
    if !begin(app, "telecharge") { return }
    let run = || -> Result<()> {
        let raw = "Accept: application/octet-stream";
        let sig = String::from_utf8(get(&f.sig, raw)?).map_err(Error::other)?;
        let setup = get(&f.setup, raw)?;
        verify(&setup, &sig, &f.version)?;
        let path = std::env::temp_dir().join("icynook-mise-a-jour.exe");
        std::fs::write(&path, setup)?;
        Command::new(path).args(["/P", "/UPDATE", "/R"]).spawn().map(drop)
    };
    if let Err(e) = run() { return fail(app, e) }
    // Encore là après une minute : l'installateur n'a pas abouti.
    std::thread::sleep(Duration::from_secs(60));
    fail(app, Error::other("l'installation n'a pas abouti"));
}

/// Personne n'a touché au clavier ni à la souris depuis dix minutes, et rien n'est en plein écran.
fn idle(app: &AppHandle) -> bool {
    let mut i = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    let still = unsafe { GetLastInputInfo(&mut i) != 0 && GetTickCount().wrapping_sub(i.dwTime) > 600_000 };
    still && app.state::<Docks>().get().full.is_empty()
}

pub fn watch(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(20)); // laisse le bureau s'installer
    for turn in 0u32.. {
        let mode = app.state::<Docks>().get().cfg.mises_a_jour;
        // Toutes les six heures.
        if turn % 72 == 0 && mode != MisesAJour::Jamais { check(&app) }
        if mode == MisesAJour::Seules && (turn == 0 || idle(&app)) { install(&app) }
        std::thread::sleep(Duration::from_secs(300));
    }
}

#[tauri::command]
pub fn maj(app: AppHandle, action: String) {
    std::thread::spawn(move || if action == "installer" { install(&app) } else { check(&app) });
}

#[tauri::command]
pub fn notes() -> &'static str { NOTES }

pub fn check_rules() {
    assert!(newer("0.2.0", "0.1.9") && newer("v0.10.0", "0.9.9") && newer("1.0.0", "0.99.99"));
    for v in ["0.2.0", "0.1.9", "0.3", "0.3.0.1", "0.3.0-beta", "", "x.y.z"] { assert!(!newer(v, "0.2.0"), "{v}") }
    let json = |sig: &str, host: &str| format!(r#"{{"tag_name":"v0.3.0","body":"- Son","assets":[{{"name":"Icynook_0.3.0_x64-setup.exe","url":"{host}/releases/assets/1"}},{{"name":"Icynook_0.3.0_x64-setup.exe{sig}","url":"{host}/releases/assets/2"}}]}}"#);
    let read = |j: String, now: &str| read_release(j.as_bytes(), now).unwrap();
    assert_eq!(read(json(".minisig", REPO), "0.2.0").map(|f| (f.version, f.notes)), Some(("0.3.0".into(), "- Son".into())));
    assert!(read(json(".minisig", "https://api.github.com/repos/Shleidja/Autre-nom"), "0.2.0").is_some());
    assert_eq!(read(json(".minisig", REPO), "0.3.0"), None);
    assert_eq!(read(json(".txt", REPO), "0.2.0"), None);
    assert_eq!(read(json(".minisig", "https://exemple.fr"), "0.2.0"), None);
    assert!(PublicKey::from_base64(KEY).is_ok() && verify(b"faux", "faux", "0.3.0").is_err());
    let me = env!("CARGO_PKG_VERSION");
    assert!(NOTES.contains(&format!("\n## {me} ")), "la version {me} n'a pas de notes");
}
