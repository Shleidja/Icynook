//! Icynook s'appelait « Mode Mac » en 0.1 : on reprend ses réglages, puis on la retire.
// ponytail: à supprimer quand plus personne n'aura la 0.1
use crate::settings;
use std::{env, fs, io, os::windows::process::CommandExt, path::PathBuf, process::Command};

/// Les raccourcis épinglés sont notés avec leur chemin complet dans les réglages.
fn moved(config: &str) -> String { config.replace(r"\\ModeMac\\raccourcis\\", r"\\Icynook\\raccourcis\\") }

/// Appelé par l'installateur, avant le premier lancement. Sans effet s'il n'y a pas de 0.1.
pub fn adopt() -> io::Result<()> {
    let dir = |name: &str| env::var_os(name).map(PathBuf::from).ok_or_else(|| io::Error::other(format!("{name} introuvable")));
    let (local, roaming) = (dir("LOCALAPPDATA")?, dir("APPDATA")?);
    let old = local.join("Mode Mac");
    let (exe, uninstall) = (old.join("mode-mac.exe"), old.join("uninstall.exe"));
    // Elle rend d'abord le bureau, sinon on continuerait avec des barres masquées.
    if exe.exists() && !Command::new(&exe).arg("--quit").status()?.success() { return Err(io::Error::other("Mode Mac ne se ferme pas")) }
    let (from, to) = (roaming.join("ModeMac"), roaming.join("Icynook"));
    if from.exists() && !to.join("config.json").exists() {
        let _ = fs::remove_dir(&to); // seulement s'il est vide
        fs::rename(&from, &to)?;
        let cfg = to.join("config.json");
        if let Ok(text) = fs::read_to_string(&cfg) { crate::shell::write_atomic(&cfg, moved(&text).as_bytes())?; }
    }
    let startup = settings::has_startup("ModeMac");
    if uninstall.exists() {
        // `_?=` : sans copie dans un dossier temporaire, donc on peut attendre la fin.
        Command::new(&uninstall).raw_arg(format!("/S _?={}", old.display())).status()?;
        let _ = fs::remove_file(&uninstall).and_then(|_| fs::remove_dir(&old));
        let _ = fs::remove_dir_all(local.join("fr.modemac.proto")); // cache d'affichage
        let _ = fs::remove_dir(&from); // recréé vide par la 0.1 en partant
    }
    if startup { settings::set_startup(true)? }
    Ok(())
}

pub fn check_rules() {
    assert_eq!(moved(r#"{"lancer":"C:\\U\\Roaming\\ModeMac\\raccourcis\\a.lnk"}"#), r#"{"lancer":"C:\\U\\Roaming\\Icynook\\raccourcis\\a.lnk"}"#);
}
