//! Icynook was called "Mode Mac" in 0.1: take over its settings, then remove it.
// ponytail: delete once nobody runs 0.1 any more
use crate::settings;
use std::{env, fs, io, os::windows::process::CommandExt, path::PathBuf, process::Command};

/// Pinned shortcuts are stored with their full path.
fn moved(config: &str) -> String { config.replace(r"\\ModeMac\\raccourcis\\", r"\\Icynook\\raccourcis\\") }

/// Called by the installer, before the first run. Does nothing without a 0.1.
pub fn adopt() -> io::Result<()> {
    let dir = |name: &str| env::var_os(name).map(PathBuf::from).ok_or_else(|| io::Error::other(format!("{name} not found")));
    let (local, roaming) = (dir("LOCALAPPDATA")?, dir("APPDATA")?);
    let old = local.join("Mode Mac");
    let (exe, uninstall) = (old.join("mode-mac.exe"), old.join("uninstall.exe"));
    // It gives the desktop back first, otherwise we would carry on with hidden taskbars.
    if exe.exists() && !Command::new(&exe).arg("--quit").status()?.success() { return Err(io::Error::other("Mode Mac does not quit")) }
    let (from, to) = (roaming.join("ModeMac"), roaming.join("Icynook"));
    if from.exists() && !to.join("config.json").exists() {
        let _ = fs::remove_dir(&to); // only if empty
        fs::rename(&from, &to)?;
        let cfg = to.join("config.json");
        if let Ok(text) = fs::read_to_string(&cfg) { crate::shell::write_atomic(&cfg, moved(&text).as_bytes())?; }
    }
    let startup = settings::has_startup("ModeMac");
    if uninstall.exists() {
        // `_?=`: no copy to a temporary folder, so we can wait for the end.
        Command::new(&uninstall).raw_arg(format!("/S _?={}", old.display())).status()?;
        let _ = fs::remove_file(&uninstall).and_then(|_| fs::remove_dir(&old));
        let _ = fs::remove_dir_all(local.join("fr.modemac.proto")); // display cache
        let _ = fs::remove_dir(&from); // 0.1 recreates it, empty, on its way out
    }
    if startup { settings::write_startup(true)? }
    Ok(())
}

pub fn check_rules() {
    assert_eq!(moved(r#"{"lancer":"C:\\U\\Roaming\\ModeMac\\raccourcis\\a.lnk"}"#), r#"{"lancer":"C:\\U\\Roaming\\Icynook\\raccourcis\\a.lnk"}"#);
}
