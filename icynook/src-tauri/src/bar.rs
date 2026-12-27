//! La barre du haut : ce que font ses menus et ses icônes.
use crate::{apps, dock, shell, warn};
use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_LWIN, VK_N};

/// Les dossiers du menu Aller.
const PLACES: [&str; 6] = ["shell:Personal", "shell:Downloads", "shell:My Pictures", "shell:Desktop", "shell:MyComputerFolder", "shell:RecycleBinFolder"];

#[tauri::command]
pub fn barre(app: AppHandle, win: WebviewWindow, action: String) -> Result<(), String> {
    if PLACES.contains(&action.as_str()) {
        std::thread::spawn(move || if let Err(e) = apps::launch(&action) { warn(e) });
        return Ok(());
    }
    match action.as_str() {
        "demarrer" => shell::press(&[VK_LWIN]),
        "panneaux" => shell::press(&[VK_LWIN, VK_A]),
        "notifications" => shell::press(&[VK_LWIN, VK_N]),
        "icones" => dock::peek(&app),
        "reglages" => crate::settings::open(app, Some(win.label().into()), ""),
        "maj" => crate::settings::open(app, Some(win.label().into()), "maj"),
        "windows" => crate::toggle(app),
        "quitter" => crate::quit(&app),
        "lier" => dock::change(&app, |c, _| c.lies = !c.lies, &win),
        "toutes" => dock::change(&app, |c, _| c.toutes = !c.toutes, &win),
        _ => {
            // Le reste concerne l'application la plus en avant de cet écran.
            let (item, front) = dock::front(&app, win.label()).ok_or("aucune fenêtre sur cet écran")?;
            match action.as_str() {
                "nouvelle" => { std::thread::spawn(move || if let Err(e) = apps::launch(&item.lancer) { warn(format!("{} : {e}", item.nom)) }); }
                "masquer" => item.fenetres.iter().for_each(|&h| apps::minimize(h)),
                "tout-fermer" => item.fenetres.iter().for_each(|&h| apps::close(h)),
                "reduire" => apps::minimize(front),
                "agrandir" => apps::toggle_maximize(front),
                "fermer" => apps::close(front),
                _ => return Err("action inconnue".into()),
            }
        }
    }
    Ok(())
}
