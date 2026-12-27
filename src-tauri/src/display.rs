//! Brightness of each screen, asked to the screen itself (DDC/CI).
// ponytail: external screens only; laptop panels need WMI (WmiMonitorBrightnessMethods), when someone has one
use crate::dock::Docks;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use windows::Win32::{
    Devices::Display::{DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR},
    Foundation::{HANDLE, POINT},
    Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONEAREST},
};

#[derive(Serialize)]
pub struct Light { id: String, name: String, value: u32 }

type Rect = (i32, i32, i32, i32);

/// Runs `work` on the physical screen behind this rectangle.
fn with<T>(r: Rect, work: impl Fn(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let m = MonitorFromPoint(POINT { x: r.0 + r.2 / 2, y: r.1 + r.3 / 2 }, MONITOR_DEFAULTTONEAREST);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
        let mut all = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(m, &mut all).ok()?;
        let done = all.iter().find_map(|p| work(p.hPhysicalMonitor));
        let _ = DestroyPhysicalMonitors(&all);
        done
    }
}

/// Lowest, current and highest value the screen accepts.
fn range(h: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut low, mut now, mut high) = (0, 0, 0);
    (unsafe { GetMonitorBrightness(h, &mut low, &mut now, &mut high) } != 0 && high > low).then_some((low, now, high))
}

fn to_percent((low, now, high): (u32, u32, u32)) -> u32 { (now.clamp(low, high) - low) * 100 / (high - low) }
fn from_percent(v: u32, (low, _, high): (u32, u32, u32)) -> u32 { low + (high - low) * v.min(100) / 100 }

fn screens(app: &AppHandle) -> Vec<(String, String, Rect)> {
    app.state::<Docks>().get().screens.iter().map(|s| (s.id.clone(), s.name(), s.rect)).collect()
}

/// Only the screens that answer: some do not, and some have it turned off in their own menu.
#[tauri::command]
pub async fn display(app: AppHandle) -> Vec<Light> {
    screens(&app).into_iter().filter_map(|(id, name, r)| with(r, range).map(|b| Light { id, name, value: to_percent(b) })).collect()
}

#[tauri::command]
pub async fn set_brightness(app: AppHandle, id: String, value: u32) -> Result<(), String> {
    let r = screens(&app).into_iter().find(|s| s.0 == id).ok_or("unknown screen")?.2;
    with(r, |h| range(h).filter(|b| unsafe { SetMonitorBrightness(h, from_percent(value, *b)) } != 0)).map(drop).ok_or_else(|| "the screen refused".into())
}

pub fn check_rules() {
    for b in [(0, 0, 100), (20, 20, 80), (0, 0, 255)] {
        assert_eq!((to_percent(b), from_percent(0, b), from_percent(100, b), from_percent(900, b)), (0, b.0, b.2, b.2));
    }
    assert_eq!(to_percent((0, 50, 100)), 50);
}
