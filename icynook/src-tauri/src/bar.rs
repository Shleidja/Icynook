//! The top bar: what its menus and icons do.
use crate::{apps, dock, shell, warn};
use tauri::{AppHandle, WebviewWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_LWIN, VK_N};

#[tauri::command]
pub fn bar_action(app: AppHandle, win: WebviewWindow, action: String) -> Result<(), String> {
    match action.as_str() {
        "windows-start" => shell::press(&[VK_LWIN]),
        "start" | "search" => { crate::launcher::open(&app, &action); }
        "quick-settings" => shell::press(&[VK_LWIN, VK_A]),
        "notifications" => shell::press(&[VK_LWIN, VK_N]),
        "tray" => dock::peek(&app),
        "sound-settings" => { std::thread::spawn(|| if let Err(e) = apps::launch("ms-settings:sound") { warn(e) }); }
        "settings" => crate::settings::open(app, Some(win.label().into()), ""),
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
