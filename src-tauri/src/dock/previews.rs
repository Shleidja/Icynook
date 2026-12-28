//! The windows of an application, shown live next to its icon. Windows draws them itself over the page of the dock.
use crate::{apps, dock};
use serde::Serialize;
use std::{cell::RefCell, collections::HashMap};
use tauri::{AppHandle, WebviewWindow};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{
        DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties, DWM_THUMBNAIL_PROPERTIES,
        DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
    },
};

#[derive(Serialize)]
pub struct View { id: isize, title: String, minimized: bool, active: bool }

/// The open windows of an item of this dock.
#[tauri::command]
pub async fn views(app: AppHandle, win: WebviewWindow, key: String) -> Result<Vec<View>, String> {
    let mut ids = dock::find(&app, win.label(), &key)?.windows;
    ids.sort(); // Windows gives the most recent first: they would swap places at each click.
    let front = apps::foreground();
    Ok(ids.into_iter().map(|id| View { id, title: apps::title(id), minimized: apps::is_minimized(id), active: id == front }).collect())
}

/// Brings one of these windows to the front, or closes it.
#[tauri::command]
pub fn view_action(app: AppHandle, win: WebviewWindow, key: String, id: isize, action: String) -> Result<(), String> {
    if !dock::find(&app, win.label(), &key)?.windows.contains(&id) { return Err("unknown window".into()) }
    match action.as_str() { "show" => apps::focus(id), "close" => apps::close(id), _ => return Err("unknown action".into()) }
    Ok(())
}

// By dock, then by window. They belong to the main thread.
thread_local! { static SHOTS: RefCell<HashMap<String, HashMap<isize, isize>>> = RefCell::default(); }

/// Largest rectangle with the proportions of `size` inside `r` (left, top, width, height), in its middle. Never larger than the window itself.
fn fit(size: (i32, i32), r: [i32; 4]) -> RECT {
    let scale = (r[2] as f64 / size.0.max(1) as f64).min(r[3] as f64 / size.1.max(1) as f64).min(1.0);
    let (w, h) = ((size.0 as f64 * scale) as i32, (size.1 as f64 * scale) as i32);
    let (x, y) = (r[0] + (r[2] - w) / 2, r[1] + (r[3] - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Draws these windows in these rectangles of the dock window, and removes the other ones.
#[tauri::command]
pub async fn shots(app: AppHandle, win: WebviewWindow, key: String, list: Vec<(isize, [i32; 4])>, opacity: f32) -> Result<(), String> {
    let known = if list.is_empty() { vec![] } else { dock::find(&app, win.label(), &key)?.windows };
    let (label, to) = (win.label().to_owned(), win.hwnd().map_err(|e| e.to_string())?.0 as isize);
    win.run_on_main_thread(move || SHOTS.with_borrow_mut(|all| {
        let mine = all.entry(label).or_default();
        mine.retain(|id, shot| { let keep = list.iter().any(|l| l.0 == *id); if !keep { let _ = unsafe { DwmUnregisterThumbnail(*shot) }; } keep });
        for (id, r) in list.into_iter().filter(|l| known.contains(&l.0)) {
            let draw = || -> windows::core::Result<isize> {
                unsafe {
                    let shot = match mine.get(&id) { Some(s) => *s, None => DwmRegisterThumbnail(HWND(to as _), HWND(id as _))? };
                    let size = DwmQueryThumbnailSourceSize(shot).map_or((r[2], r[3]), |s| (s.cx, s.cy));
                    let _ = DwmUpdateThumbnailProperties(shot, &DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_OPACITY | DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                        rcDestination: fit(size, r), opacity: (opacity.clamp(0.0, 1.0) * 255.0) as u8, fVisible: true.into(), ..Default::default()
                    });
                    Ok(shot)
                }
            };
            // A window that just closed: the page hears about it soon.
            if let Ok(shot) = draw() { mine.insert(id, shot); }
        }
    })).map_err(|e| e.to_string())
}

pub fn check_rules() {
    let r = |l, t, r, b| RECT { left: l, top: t, right: r, bottom: b };
    assert_eq!(fit((1920, 1080), [10, 10, 192, 192]), r(10, 52, 202, 160));
    assert_eq!(fit((500, 1000), [0, 0, 200, 100]), r(75, 0, 125, 100));
    assert_eq!(fit((50, 50), [0, 0, 200, 100]), r(75, 25, 125, 75)); // a small window stays small
}
