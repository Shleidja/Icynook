//! Updates: finds the latest version on GitHub, checks its signature, then runs its installer.
use crate::{config::Updates, i18n, dock::{self, Docks}, settings, shell};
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
/// Only what is signed with the matching private key, kept out of the repository, can be installed.
const KEY: &str = "RWSe2qZ42izUkt87PZyYxr3XTqj1HGNi7o3r9vR+NbD+iRp2Cpm5jIL9";
/// When this build was made, if it is one to try before its version is out (scripts/release.mjs). ISO 8601, in UTC.
pub const TEST: Option<&str> = option_env!("ICYNOOK_TEST");
const NO_WINDOW: u32 = 0x0800_0000;

/// The notes of every version, this one included.
const NOTES: &str = include_str!("../../docs/CHANGELOG.md");
const NOTES_FR: &str = include_str!("../../docs/CHANGELOG.fr.md");
/// Up to 0.8.1, a release on GitHub also carries its notes in French, under this title. Then in English only.
const FRENCH: &str = "\n# Français\n";

fn notes_for(body: &str, french: bool) -> &str {
    let (en, fr) = body.split_once(FRENCH).unwrap_or((body, body));
    if french { fr } else { en }.trim()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found { pub version: String, notes: String, #[serde(skip)] setup: String, #[serde(skip)] sig: String }

/// What the settings show. `state`: empty, checking, latest, downloading or error.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Update { pub available: Option<Found>, state: &'static str, error: String }

fn number(v: &str) -> Option<[u32; 3]> {
    let mut n = v.trim_start_matches('v').split('.').map(|p| p.parse().ok());
    let r = [n.next()??, n.next()??, n.next()??];
    n.next().is_none().then_some(r)
}

fn newer(v: &str, than: &str) -> bool { number(v).zip(number(than)).is_some_and(|(a, b)| a > b) }

/// curl ships with Windows. The token goes through standard input: it does not show in the process list.
pub fn curl(url: &str, accept: &str, token: Option<&str>) -> Result<Vec<u8>> {
    let exe = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe");
    let mut c = Command::new(exe)
        .args(["-qsSfL", "--proto", "=https", "--connect-timeout", "15", "--max-time", "600", "--max-filesize", "100000000", "-H", accept, "-K", "-", url])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(NO_WINDOW).spawn()?;
    if let (Some(mut i), Some(t)) = (c.stdin.take(), token) { writeln!(i, "header = \"Authorization: Bearer {t}\"")?; }
    let out = c.wait_with_output()?;
    if out.status.success() { Ok(out.stdout) } else { Err(Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned())) }
}

/// Private repository: ask GitHub CLI for its access, if installed and signed in. Nothing is stored.
fn token() -> Option<String> {
    let out = Command::new("gh").args(["auth", "token"]).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_WINDOW).output().ok()?;
    let t = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(t)
}

fn get(url: &str, accept: &str) -> Result<Vec<u8>> {
    curl(url, accept, None).or_else(|e| match token() { Some(t) => curl(url, accept, Some(&t)), None => Err(e) })
}

fn setup_name(version: &str) -> String { format!("Icynook_{version}_x64-setup.exe") }

/// The latest version, if newer than `now` and complete. A build to try carries the number of the version it announces:
/// that same number, published after it was made, replaces it.
fn read_release(json: &[u8], now: &str, test: Option<&str>) -> Result<Option<Found>> {
    let v: Value = serde_json::from_slice(json)?;
    let version = v["tag_name"].as_str().unwrap_or("").trim_start_matches('v').to_owned();
    let final_one = version == now && test.is_some_and(|made| v["published_at"].as_str().is_some_and(|out| out > made));
    if !newer(&version, now) && !final_one { return Ok(None) }
    let link = |name: String| v["assets"].as_array().into_iter().flatten().find(|a| a["name"] == *name)
        .and_then(|a| a["url"].as_str()).filter(|u| u.starts_with("https://api.github.com/repos/") && u.contains("/releases/assets/")).map(str::to_owned);
    let (setup, sig) = (link(setup_name(&version)), link(setup_name(&version) + ".minisig"));
    // The repository may have been renamed: GitHub redirects, but its links carry the new name. The signature is what counts.
    // A release being uploaded does not have all its files yet: it will be seen next time.
    let (Some(setup), Some(sig)) = (setup, sig) else { return Ok(None) };
    Ok(Some(Found { version, notes: notes_for(&v["body"].as_str().unwrap_or("").replace("\r\n", "\n"), i18n::french()).into(), setup, sig }))
}

/// The notes of every version after `now`, up to this one, the latest first. Nothing if they cannot be read.
fn since(json: &[u8], now: &str, last: &str, french: bool) -> Option<String> {
    let v: Value = serde_json::from_slice(json).ok()?;
    let mut all: Vec<(&str, String)> = v.as_array()?.iter().filter(|r| r["draft"] != true && r["prerelease"] != true)
        .map(|r| (r["tag_name"].as_str().unwrap_or("").trim_start_matches('v'), r["body"].as_str().unwrap_or("").replace("\r\n", "\n")))
        .filter(|(n, _)| newer(n, now) && !newer(n, last)).collect();
    all.sort_by_key(|(n, _)| std::cmp::Reverse(number(n)));
    all.first().is_some_and(|(n, _)| *n == last).then(|| all.iter().map(|(n, body)| format!("## {n}\n\n{}\n", notes_for(body, french))).collect::<Vec<_>>().join("\n"))
}

/// The signature also covers the file name: an old version cannot pass itself off as a new one.
fn verify(setup: &[u8], sig: &str, version: &str) -> Result<()> {
    let bad = |_| Error::other("signature refused: nothing was installed");
    let sig = Signature::decode(sig).map_err(bad)?;
    PublicKey::from_base64(KEY).and_then(|k| k.verify(setup, &sig, false)).map_err(bad)?;
    if sig.trusted_comment().ends_with(&format!("file:{}", setup_name(version))) { Ok(()) } else { Err(Error::other("this file is not the announced version")) }
}

/// Before publishing: installed copies must accept this installer, whose signature is beside it.
pub fn verify_file(setup: &str) -> Result<()> {
    verify(&std::fs::read(setup)?, &std::fs::read_to_string(format!("{setup}.minisig"))?, env!("CARGO_PKG_VERSION"))
}

fn set(app: &AppHandle, change: impl FnOnce(&mut Update)) {
    change(&mut app.state::<Docks>().get().update);
    if shell::is_active() { dock::refresh(app) } else { settings::push(app) }
}

fn fail(app: &AppHandle, e: Error) { set(app, |m| { m.state = "error"; m.error = e.to_string() }) }

/// One check or installation at a time.
fn begin(app: &AppHandle, state: &'static str) -> bool {
    if matches!(app.state::<Docks>().get().update.state, "checking" | "downloading") { return false }
    set(app, |m| { m.state = state; m.error.clear() });
    true
}

fn check(app: &AppHandle) {
    if !begin(app, "checking") { return }
    let now = app.package_info().version.to_string();
    match get(&format!("{REPO}/releases/latest"), "Accept: application/vnd.github+json").and_then(|b| read_release(&b, &now, TEST)) {
        Ok(Some(mut f)) => {
            let all = get(&format!("{REPO}/releases?per_page=50"), "Accept: application/vnd.github+json").ok();
            f.notes = all.and_then(|b| since(&b, &now, &f.version, i18n::french())).unwrap_or_else(|| format!("## {}\n\n{}", f.version, f.notes));
            set(app, |m| { m.state = ""; m.available = Some(f) })
        }
        Ok(None) => set(app, |m| { m.state = "latest"; m.available = None }),
        Err(e) => fail(app, e),
    }
}

/// The installer asks Icynook to quit by itself, then starts it again.
fn install(app: &AppHandle) {
    let Some(f) = app.state::<Docks>().get().update.available.clone() else { return };
    if !begin(app, "downloading") { return }
    let run = || -> Result<()> {
        let raw = "Accept: application/octet-stream";
        let sig = String::from_utf8(get(&f.sig, raw)?).map_err(Error::other)?;
        let setup = get(&f.setup, raw)?;
        verify(&setup, &sig, &f.version)?;
        let path = std::env::temp_dir().join("icynook-update.exe");
        std::fs::write(&path, setup)?;
        Command::new(path).args(["/P", "/UPDATE", "/R"]).spawn().map(drop)
    };
    if let Err(e) = run() { return fail(app, e) }
    // Still here after a minute: the installer did not go through.
    std::thread::sleep(Duration::from_secs(60));
    fail(app, Error::other("the installation did not go through"));
}

/// Nobody has touched the keyboard or the mouse for ten minutes, and nothing is full screen.
fn idle(app: &AppHandle) -> bool {
    let mut i = LASTINPUTINFO { cbSize: 8, dwTime: 0 };
    let still = unsafe { GetLastInputInfo(&mut i) != 0 && GetTickCount().wrapping_sub(i.dwTime) > 600_000 };
    still && app.state::<Docks>().get().full.is_empty()
}

pub fn watch(app: AppHandle) {
    std::thread::sleep(Duration::from_secs(20)); // lets the desktop settle
    for turn in 0u32.. {
        let mode = app.state::<Docks>().get().cfg.updates;
        // Every six hours.
        if turn % 72 == 0 && mode != Updates::Never { check(&app) }
        if mode == Updates::Auto && (turn == 0 || idle(&app)) { install(&app) }
        std::thread::sleep(Duration::from_secs(300));
    }
}

#[tauri::command]
pub fn update(app: AppHandle, action: String) {
    std::thread::spawn(move || if action == "install" { install(&app) } else { check(&app) });
}

#[tauri::command]
pub fn release_notes() -> &'static str { if i18n::french() { NOTES_FR } else { NOTES } }

pub fn check_rules() {
    assert!(newer("0.2.0", "0.1.9") && newer("v0.10.0", "0.9.9") && newer("1.0.0", "0.99.99"));
    for v in ["0.2.0", "0.1.9", "0.3", "0.3.0.1", "0.3.0-beta", "", "x.y.z"] { assert!(!newer(v, "0.2.0"), "{v}") }
    let json = |sig: &str, host: &str| format!(r#"{{"tag_name":"v0.3.0","published_at":"2026-12-27T15:52:10Z","body":"- Sound","assets":[{{"name":"Icynook_0.3.0_x64-setup.exe","url":"{host}/releases/assets/1"}},{{"name":"Icynook_0.3.0_x64-setup.exe{sig}","url":"{host}/releases/assets/2"}}]}}"#);
    let read = |j: String, now: &str| read_release(j.as_bytes(), now, None).unwrap();
    assert_eq!(read(json(".minisig", REPO), "0.2.0").map(|f| (f.version, f.notes)), Some(("0.3.0".into(), "- Sound".into())));
    assert!(read(json(".minisig", "https://api.github.com/repos/Shleidja/Other-name"), "0.2.0").is_some());
    assert_eq!(read(json(".minisig", REPO), "0.3.0"), None);
    let tried = |made: &str| read_release(json(".minisig", REPO).as_bytes(), "0.3.0", Some(made)).unwrap().is_some();
    assert!(tried("2026-12-27T14:00:00.123Z") && !tried("2026-12-28T09:00:00.123Z")); // tried before it was out, then a later try
    assert_eq!(read(json(".txt", REPO), "0.2.0"), None);
    assert_eq!(read(json(".minisig", "https://example.com"), "0.2.0"), None);
    let all = serde_json::json!([{ "tag_name": "v0.9.0", "body": "- Nine" }, { "tag_name": "v0.10.0", "body": format!("- Ten\n{FRENCH}\n- Dix") }, { "tag_name": "v0.8.0", "body": "- Eight" },
        { "tag_name": "v0.11.0", "draft": true }, { "tag_name": "v0.12.0", "body": "- Later" }]).to_string();
    assert_eq!(since(all.as_bytes(), "0.8.0", "0.10.0", true).as_deref(), Some("## 0.10.0\n\n- Dix\n\n## 0.9.0\n\n- Nine\n"));
    assert_eq!((since(all.as_bytes(), "0.8.0", "0.13.0", false), since(b"{}", "0.8.0", "0.9.0", false)), (None, None));
    assert!(PublicKey::from_base64(KEY).is_ok() && verify(b"fake", "fake", "0.3.0").is_err());
    let me = env!("CARGO_PKG_VERSION");
    assert!(NOTES.contains(&format!("\n## {me} ")), "version {me} has no notes");
}
