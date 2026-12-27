//! The top bar: what its menus and icons do.
use crate::{apps, dock, shell, warn};
use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LWIN;

#[tauri::command]
pub fn bar_action(app: AppHandle, win: WebviewWindow, action: String) -> Result<(), String> {
    match action.as_str() {
        "windows-start" => shell::press(&[VK_LWIN]),
        "start" | "search" => { crate::panels::launcher::open(&app, &action); }
        "tray" => dock::peek(&app),
        "sound-settings" => { std::thread::spawn(|| if let Err(e) = apps::launch("ms-settings:sound") { warn(e) }); }
        "settings" => crate::settings::open(app, Some(win.label().into()), ""),
        "element-settings" => crate::settings::open(app, Some(win.label().into()), "elements"),
        a if a.starts_with("hide:") => dock::change(&app, |c, id| c.dock_mut(id).hide(&a[5..]), &win),
        "start-settings" => crate::settings::open(app, Some(win.label().into()), "start"),
        "updates" => crate::settings::open(app, Some(win.label().into()), "updates"),
        "windows" => crate::toggle(app),
        "quit" => crate::quit(&app),
        _ => {
            // Everything else is about the front-most application of this screen.
            let (item, front) = dock::front(&app, win.label()).ok_or("no window on this screen")?;
            match action.as_str() {
                "new" => { std::thread::spawn(move || if let Err(e) = apps::launch(&item.launch) { warn(format!("{}: {e}", item.name)) }); }
                "hide" => item.windows.iter().for_each(|&h| apps::minimize(h)),
                "close-all" => item.windows.iter().for_each(|&h| apps::close(h)),
                "minimize" => apps::minimize(front),
                "maximize" => apps::toggle_maximize(front),
                "close" => apps::close(front),
                _ => return Err("unknown action".into()),
            }
        }
    }
    Ok(())
}
