//! The desktop icons: read their places and give them back, with Explorer's official API.
use crate::{apps, dock::Docks, shell};
use std::{collections::BTreeMap, mem, sync::{atomic::{AtomicU64, Ordering}, mpsc, Mutex, MutexGuard}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};
use windows::{
    core::{Interface, Result, BOOL},
    Win32::{
        Foundation::{E_FAIL, LPARAM, POINT, RECT, TRUE},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        System::{Com::{CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_ALL}, Variant::VARIANT},
        UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}, WindowsAndMessaging::{GetAncestor, GetClassNameW, GetCursorPos, GetSystemMetrics, WindowFromPoint, GA_ROOT, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN}, Shell::{
            Common::ITEMIDLIST, IFolderView, IShellBrowser, IShellFolder, IShellWindows, SID_STopLevelBrowser, ShellWindows, StrRetToStrW,
            CSIDL_DESKTOP, SHGDN_FORPARSING, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH,
        }},
    },
};

/// Full name of each item, and its place in pixels.
type Places = BTreeMap<String, (i32, i32)>;

fn view() -> Result<IFolderView> {
    apps::com();
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let mut h = 0;
        let desk = all.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desk.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        browser.QueryActiveShellView()?.cast()
    }
}

/// Calls `each` with every desktop icon.
fn walk(v: &IFolderView, mut each: impl FnMut(String, *const ITEMIDLIST)) -> Result<()> {
    unsafe {
        let folder: IShellFolder = v.GetFolder()?;
        for i in 0..v.ItemCount(SVGIO_ALLVIEW)? {
            let id = v.Item(i)?;
            let mut raw = Default::default();
            let mut name = windows::core::PWSTR::null();
            if folder.GetDisplayNameOf(id, SHGDN_FORPARSING, &mut raw).is_ok() && StrRetToStrW(&mut raw, Some(id), &mut name).is_ok() {
                if let Some(n) = apps::take(name) { each(n, id) }
            }
            CoTaskMemFree(Some(id as _));
        }
    }
    Ok(())
}

/// An error if Windows arranges the icons itself: their place is not ours to decide.
fn read() -> Result<Places> {
    let v = view()?;
    if auto(&v) { return Err(windows::core::Error::from(E_FAIL)) }
    let mut out = Places::new();
    walk(&v, |name, id| if let Ok(p) = unsafe { v.GetItemPosition(id) } { out.insert(name, (p.x, p.y)); })?;
    Ok(out)
}

pub fn report() -> Result<String> { Ok(serde_json::json!({ "cell": cell(), "icons": read()? }).to_string()) }

/// GetAutoArrange answers S_FALSE when off, which `Result` does not tell apart.
fn auto(v: &IFolderView) -> bool { unsafe { (Interface::vtable(v).GetAutoArrange)(Interface::as_raw(v)).0 == 0 } }

/// Puts icons back in place, only where the cell is free: on an occupied cell,
/// Windows inserts the icon and pushes all the following ones. Returns how many moved.
fn put(wanted: &Places) -> Result<usize> {
    let (v, mut now, cell) = (view()?, read()?, cell());
    let mut n = 0;
    walk(&v, |name, id| {
        let Some(&p) = wanted.get(&name) else { return };
        if !free(&name, p, &now, cell) { return }
        if unsafe { v.SelectAndPositionItems(1, &id, Some(&POINT { x: p.0, y: p.1 }), SVSI_POSITIONITEM.0 as u32) }.is_ok() { n += 1; now.insert(name, p); }
    })?;
    Ok(n)
}

/// The icon is not already there, and no other one occupies the cell.
fn free(name: &str, p: (i32, i32), now: &Places, cell: (i32, i32)) -> bool {
    now.get(name).is_some_and(|q| *q != p) && !now.iter().any(|(n, q)| n != name && (q.0 - p.0).abs() < cell.0 / 2 && (q.1 - p.1).abs() < cell.1 / 2)
}

type Rect = (i32, i32, i32, i32);
/// A screen and its work area, in icon coordinates: left, top, right, bottom.
type Areas = Vec<(Rect, Rect)>;

fn areas() -> Areas {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            if GetMonitorInfoW(m, &mut i).as_bool() {
                // Icons count from the corner of all the screens put together.
                let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
                let r = |r: RECT| (r.left - x, r.top - y, r.right - x, r.bottom - y);
                (*(l.0 as *mut Areas)).push((r(i.rcMonitor), r(i.rcWork)));
            }
        }
        TRUE
    }
    let mut out: Areas = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

fn area_of(all: &Areas, (x, y): (i32, i32)) -> Option<(Rect, Rect)> {
    all.iter().find(|(m, _)| x >= m.0 && x < m.2 && y >= m.1 && y < m.3).copied()
}

/// The same column and row, once the work area has changed. Windows also spaces
/// the cells more or less to fill the height.
fn moved(places: &Places, (before, cell): (&Areas, (i32, i32)), (after, wide): (&Areas, (i32, i32))) -> Places {
    places.iter().filter_map(|(n, &(x, y))| {
        let (screen, old) = area_of(before, (x, y))?;
        let new = after.iter().find(|a| a.0 == screen)?.1;
        let at = |p: i32, old: i32, new: i32, c: i32, w: i32| new + (p - old).div_euclid(c) * w + (p - old).rem_euclid(c);
        Some((n.clone(), (at(x, old.0, new.0, cell.0, wide.0), at(y, old.1, new.1, cell.1, wide.1))))
    }).collect()
}

/// Does this cell stick out of the work area? Windows would push its icon away at every refresh.
/// A quarter of a cell is tolerated, as Windows does.
fn outside(p: (i32, i32), cell: (i32, i32), all: &Areas) -> bool {
    area_of(all, p).is_some_and(|(_, w)| p.0 + cell.0 > w.2 + cell.0 / 4 || p.1 + cell.1 > w.3 + cell.1 / 4)
}

/// Can the icon stay there? Not off screen (the label rarely fills the cell), nor under a dock where it could not be clicked.
fn usable(p: (i32, i32), cell: (i32, i32), all: &Areas, docks: &[Rect]) -> bool {
    area_of(all, p).is_some_and(|(m, _)| p.0 + cell.0 <= m.2 && p.1 + cell.1 * 3 / 4 <= m.3)
        && !docks.iter().any(|d| p.0 < d.2 && p.0 + cell.0 > d.0 && p.1 < d.3 && p.1 + cell.1 > d.1)
}

type Home = (Places, Areas, (i32, i32));

#[derive(Default)]
struct Keeper {
    /// Places from before the current change of the work area.
    before: Option<(Places, Areas, (i32, i32), Instant)>,
    last: Places,
    /// Places under Windows, before the mode came on. An icon the dock pushed away finds its own again.
    home: Option<Home>,
    /// Icons held outside the work area.
    kept: Places,
}

static KEEPER: Mutex<Keeper> = Mutex::new(Keeper { before: None, last: Places::new(), home: None, kept: Places::new() });
/// End of the last mouse drag, in milliseconds since `clock`.
static DRAGGED: AtomicU64 = AtomicU64::new(0);

fn keeper() -> MutexGuard<'static, Keeper> { KEEPER.lock().unwrap_or_else(|e| e.into_inner()) }

fn clock() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 60_000
}

/// Reads without ever blocking for more than a second: Explorer may be frozen.
/// Always on its own thread: COM is not set up there as on the window thread.
fn read_soon() -> Option<(Places, (i32, i32))> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(read().map(|p| (p, cell()))); });
    rx.recv_timeout(Duration::from_secs(1)).ok()?.ok()
}

/// At sign-in, gives Explorer time to lay out its icons.
pub fn wait_icons() {
    for _ in 0..12 {
        if !read_soon().is_some_and(|p| p.0.is_empty()) { return }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Call right before changing the work area of a screen.
pub fn note() {
    let pending = { let mut k = keeper(); if let Some(b) = &mut k.before { b.3 = Instant::now(); } k.before.is_some() };
    if pending { return }
    if let Some((p, cell)) = read_soon().filter(|p| !p.0.is_empty()) { keeper().before = Some((p, areas(), cell, Instant::now())); }
}

/// Icons that are no longer where we last saw them were moved by the user: that is their new home.
fn rehome(home: &mut Home, last: &Places, now: &Places, (all, cell): (&Areas, (i32, i32))) {
    let new = now.iter().filter(|(n, p)| last.get(*n) != Some(p)).map(|(n, p)| (n.clone(), *p)).collect();
    home.0.extend(moved(&new, (all, cell), (&home.1, home.2)));
}

/// Windows pushes icons a little after the change: insist, then record the result.
fn settle(app: &AppHandle) {
    let mut wanted = Places::new();
    let (places, old, pitch) = {
        let mut guard = keeper();
        let k = &mut *guard;
        let Some((places, old, pitch, _)) = &k.before else { return };
        let (places, old, pitch) = (places.clone(), old.clone(), *pitch);
        if k.home.is_some() { k.absorb(&places, &old, pitch); } else { k.home = Some((places, old, pitch)) }
        k.home.clone().unwrap()
    };
    for _ in 0..6 {
        let (now, cell) = (areas(), cell());
        let docks: Vec<Rect> = if shell::is_active() { app.state::<Docks>().get().dock_zones() } else { vec![] };
        let (x, y) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
        let docks: Vec<Rect> = docks.into_iter().map(|d| (d.0 - x, d.1 - y, d.0 - x + d.2, d.1 - y + d.3)).collect();
        wanted = moved(&places, (&old, pitch), (&now, cell));
        wanted.retain(|_, p| !outside(*p, cell, &now) || usable(*p, cell, &now, &docks));
        let _ = put(&wanted);
        std::thread::sleep(Duration::from_millis(400));
    }
    let (now, cell) = (areas(), cell());
    let mut k = keeper();
    k.before = None;
    if !shell::is_active() { k.home = None }
    k.last = read().unwrap_or_default();
    k.kept = wanted.into_iter().filter(|(_, p)| outside(*p, cell, &now)).collect();
}

fn cell() -> (i32, i32) {
    let mut p = POINT::default();
    let ok = view().and_then(|v| unsafe { v.GetSpacing(&mut p) }).is_ok();
    if ok && p.x > 0 && p.y > 0 { (p.x, p.y) } else { (96, 104) }
}

/// The icons Windows has just pushed. None if it was the user: a drag, or a sort that moves others.
/// `out` tells whether a place sticks out of the work area: an icon under the dock is not held, but Windows pushes it all the same.
fn pushed(kept: &Places, last: &Places, now: &Places, dragged: bool, out: impl Fn((i32, i32)) -> bool) -> Option<Vec<String>> {
    let moved: Vec<String> = now.iter().filter(|(n, p)| last.get(*n).is_some_and(|l| l != *p)).map(|(n, _)| n.clone()).collect();
    (!dragged && !moved.is_empty() && moved.iter().all(|n| kept.contains_key(n) || out(last[n]))).then_some(moved)
}

impl Keeper {
    /// Takes note of where the icons are now, and returns the ones to put back.
    fn absorb(&mut self, now: &Places, all: &Areas, cell: (i32, i32)) -> Places {
        let dragged = clock() - DRAGGED.load(Ordering::Relaxed) < 4000;
        let Some(moved) = pushed(&self.kept, &self.last, now, dragged, |p| outside(p, cell, all)) else {
            if let Some(h) = &mut self.home { rehome(h, &self.last, now, (all, cell)) }
            // During a refresh the desktop is empty for a moment: a missing icon is not a moved one.
            self.kept.retain(|n, p| now.get(n).is_none_or(|q| q == p));
            self.last.extend(now.clone());
            return Places::new();
        };
        let (back, gone): (Vec<_>, Vec<_>) = moved.into_iter().partition(|n| self.kept.contains_key(n));
        for n in gone { let p = now[&n]; self.last.insert(n, p); }
        back.into_iter().map(|n| { let p = self.kept[&n]; (n, p) }).collect()
    }
}

pub fn watch(app: AppHandle) {
    std::thread::spawn(watch_drag);
    let mut turn = 0u32;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        turn = turn.wrapping_add(1);
        let since = keeper().before.as_ref().map(|b| b.3.elapsed());
        match since {
            Some(t) if t > Duration::from_millis(300) => settle(&app),
            Some(_) => {}
            // ponytail: reads again every two seconds, only when there are icons to hold
            None if turn % 8 == 0 && shell::is_active() && !keeper().kept.is_empty() => {
                // Read twice: half-way through a refresh, icons are not where they will end up.
                let Ok(first) = read() else { continue };
                std::thread::sleep(Duration::from_millis(200));
                let Ok(now) = read() else { continue };
                if now != first { continue }
                let mut k = keeper();
                if k.before.is_some() { continue }
                let back = k.absorb(&now, &areas(), cell());
                drop(k);
                if !back.is_empty() { let _ = put(&back); }
            }
            None => {}
        }
    }
}

/// Is this point of the screen on the desktop itself, not on a window?
fn on_desktop(p: POINT) -> bool {
    let mut class = [0u16; 32];
    let n = unsafe { GetClassNameW(GetAncestor(WindowFromPoint(p), GA_ROOT), &mut class) } as usize;
    matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Progman" | "WorkerW")
}

/// Records drags of the desktop icons: left button held while moving, from the desktop. Elsewhere, it is none of our business.
fn watch_drag() {
    let mut from: Option<(i32, i32, bool)> = None;
    loop {
        std::thread::sleep(Duration::from_millis(40));
        let (mut p, down) = (POINT::default(), unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0);
        let _ = unsafe { GetCursorPos(&mut p) };
        match (down, from) {
            (true, None) => from = Some((p.x, p.y, on_desktop(p))),
            (true, Some(f)) if f.2 && (p.x - f.0).abs() + (p.y - f.1).abs() > 8 => DRAGGED.store(clock(), Ordering::Relaxed),
            (false, _) => from = None,
            _ => {}
        }
    }
}

pub fn check_rules() {
    let all = |l: &[(&str, (i32, i32))]| l.iter().map(|(n, p)| (n.to_string(), *p)).collect::<Places>();
    let (windows, icynook) = (vec![((0, 0, 1920, 1080), (0, 0, 1920, 1032))], vec![((0, 0, 1920, 1080), (0, 28, 1920, 996))]);
    let (tight, cell) = ((96, 100), (96, 104));
    let start = all(&[("top", (24, 2)), ("bottom", (24, 902)), ("middle", (600, 902))]);
    let on = moved(&start, (&windows, tight), (&icynook, cell));
    assert_eq!(on, all(&[("top", (24, 30)), ("bottom", (24, 966)), ("middle", (600, 966))]));
    assert_eq!(moved(&on, (&icynook, cell), (&windows, tight)), start);
    assert!(!outside((24, 902), tight, &windows) && outside((24, 966), cell, &icynook) && !outside((24, 862), cell, &icynook));
    assert!(free("top", (24, 134), &on, cell) && !free("top", (24, 966), &on, cell) && !free("top", (24, 30), &on, cell));
    let dock = [(460, 1000, 1460, 1080)];
    assert!(usable((24, 966), cell, &icynook, &dock) && !usable((600, 966), cell, &icynook, &dock));
    // The dock pushed "middle" away, then the user moved "top": both have the right home.
    let mut home = (start.clone(), windows.clone(), tight);
    let last = all(&[("top", (24, 30)), ("bottom", (24, 966)), ("middle", (696, 862))]);
    let now = all(&[("top", (120, 134)), ("bottom", (24, 966)), ("middle", (696, 862))]);
    rehome(&mut home, &last, &now, (&icynook, cell));
    assert_eq!(home.0, all(&[("top", (120, 102)), ("bottom", (24, 902)), ("middle", (600, 902))]));
    let (kept, back) = (all(&[("bottom", (24, 966))]), all(&[("top", (24, 30)), ("bottom", (408, 862))]));
    let last = all(&[("top", (24, 30)), ("bottom", (24, 966))]);
    let out = |p| outside(p, cell, &icynook);
    assert_eq!(pushed(&kept, &last, &back, false, out), Some(vec!["bottom".to_string()]));
    assert_eq!(pushed(&kept, &last, &back, true, out), None);
    assert_eq!(pushed(&kept, &last, &all(&[("top", (120, 30)), ("bottom", (408, 862))]), false, out), None);
    // An icon under the dock is pushed along with the others: only the held one comes back, and nobody forgets its home.
    let mut k = Keeper { home: Some((start.clone(), windows, tight)), last: on, kept: kept.clone(), before: None };
    let now = all(&[("top", (24, 30)), ("bottom", (408, 862)), ("middle", (504, 862))]);
    assert_eq!(k.absorb(&now, &icynook, cell), kept);
    // The desktop is read while empty: nothing is forgotten.
    assert!(k.absorb(&Places::new(), &icynook, cell).is_empty() && k.kept == kept);
    assert_eq!((k.last["middle"], k.home.unwrap().0), ((504, 862), start));
}
