//! Les icônes du bureau : lire leur place et la leur rendre, avec l'API officielle de l'Explorateur.
use crate::{apps, dock::Docks, shell};
use std::{collections::BTreeMap, mem, sync::{atomic::{AtomicU64, Ordering}, mpsc, Mutex, MutexGuard}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};
use windows::{
    core::{Interface, Result, BOOL},
    Win32::{
        Foundation::{E_FAIL, LPARAM, POINT, RECT, TRUE},
        Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
        System::{Com::{CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_ALL}, Variant::VARIANT},
        UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}, WindowsAndMessaging::{GetCursorPos, GetSystemMetrics, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN}, Shell::{
            Common::ITEMIDLIST, IFolderView, IShellBrowser, IShellFolder, IShellWindows, SID_STopLevelBrowser, ShellWindows, StrRetToStrW,
            CSIDL_DESKTOP, SHGDN_FORPARSING, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP, SWFO_NEEDDISPATCH,
        }},
    },
};

/// Nom complet de chaque élément, et sa place en pixels.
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

/// Appelle `each` avec chaque icône du bureau.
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

/// Une erreur si Windows range lui-même les icônes : leur place ne nous appartient pas.
fn read() -> Result<Places> {
    let v = view()?;
    if auto(&v) { return Err(windows::core::Error::from(E_FAIL)) }
    let mut out = Places::new();
    walk(&v, |name, id| if let Ok(p) = unsafe { v.GetItemPosition(id) } { out.insert(name, (p.x, p.y)); })?;
    Ok(out)
}

pub fn report() -> Result<String> { Ok(serde_json::json!({ "case": cell(), "icones": read()? }).to_string()) }

/// GetAutoArrange répond S_FALSE quand c'est éteint, ce que `Result` ne distingue pas.
fn auto(v: &IFolderView) -> bool { unsafe { (Interface::vtable(v).GetAutoArrange)(Interface::as_raw(v)).0 == 0 } }

/// Remet des icônes à leur place, seulement si elle est libre : sur une case occupée,
/// Windows insère l'icône et pousse toutes les suivantes. Répond combien ont bougé.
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

/// L'icône n'est pas déjà là, et aucune autre n'occupe la case.
fn free(name: &str, p: (i32, i32), now: &Places, cell: (i32, i32)) -> bool {
    now.get(name).is_some_and(|q| *q != p) && !now.iter().any(|(n, q)| n != name && (q.0 - p.0).abs() < cell.0 / 2 && (q.1 - p.1).abs() < cell.1 / 2)
}

type Rect = (i32, i32, i32, i32);
/// Un écran et sa zone libre, dans les coordonnées des icônes : gauche, haut, droite, bas.
type Areas = Vec<(Rect, Rect)>;

fn areas() -> Areas {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        let mut i = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            if GetMonitorInfoW(m, &mut i).as_bool() {
                // Les icônes comptent depuis le coin de tous les écrans réunis.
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

/// La même colonne et la même rangée, quand la zone libre a changé. Windows écarte aussi
/// plus ou moins les cases pour remplir la hauteur.
fn moved(places: &Places, (before, cell): (&Areas, (i32, i32)), (after, wide): (&Areas, (i32, i32))) -> Places {
    places.iter().filter_map(|(n, &(x, y))| {
        let (screen, old) = area_of(before, (x, y))?;
        let new = after.iter().find(|a| a.0 == screen)?.1;
        let at = |p: i32, old: i32, new: i32, c: i32, w: i32| new + (p - old).div_euclid(c) * w + (p - old).rem_euclid(c);
        Some((n.clone(), (at(x, old.0, new.0, cell.0, wide.0), at(y, old.1, new.1, cell.1, wide.1))))
    }).collect()
}

/// Cette case sort-elle de la zone libre ? Windows en repousserait l'icône à chaque actualisation.
/// Un quart de case est toléré, comme il le fait lui-même.
fn outside(p: (i32, i32), cell: (i32, i32), all: &Areas) -> bool {
    area_of(all, p).is_some_and(|(_, w)| p.0 + cell.0 > w.2 + cell.0 / 4 || p.1 + cell.1 > w.3 + cell.1 / 4)
}

/// Peut-on l'y laisser ? Pas hors de l'écran, ni sous un dock où on ne pourrait plus cliquer.
fn usable(p: (i32, i32), cell: (i32, i32), all: &Areas, docks: &[Rect]) -> bool {
    area_of(all, p).is_some_and(|(m, _)| p.0 + cell.0 <= m.2 && p.1 + cell.1 <= m.3)
        && !docks.iter().any(|d| p.0 < d.2 && p.0 + cell.0 > d.0 && p.1 < d.3 && p.1 + cell.1 > d.1)
}

#[derive(Default)]
struct Keeper {
    /// Places d'avant le changement en cours de la zone libre.
    before: Option<(Places, Areas, (i32, i32), Instant)>,
    last: Places,
    /// Icônes gardées hors de la zone libre.
    kept: Places,
}

static KEEPER: Mutex<Keeper> = Mutex::new(Keeper { before: None, last: Places::new(), kept: Places::new() });
/// Fin du dernier glisser à la souris, en millisecondes depuis `clock`.
static DRAGGED: AtomicU64 = AtomicU64::new(0);

fn keeper() -> MutexGuard<'static, Keeper> { KEEPER.lock().unwrap_or_else(|e| e.into_inner()) }

fn clock() -> u64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64 + 60_000
}

/// Lit sans jamais bloquer plus d'une seconde : l'Explorateur peut être figé.
/// Toujours sur un fil à part : COM n'y est pas réglé comme sur celui des fenêtres.
fn read_soon() -> Option<(Places, (i32, i32))> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let _ = tx.send(read().map(|p| (p, cell()))); });
    rx.recv_timeout(Duration::from_secs(1)).ok()?.ok()
}

/// À l'ouverture de session, laisse à l'Explorateur le temps de poser ses icônes.
pub fn wait_icons() {
    for _ in 0..12 {
        if !read_soon().is_some_and(|p| p.0.is_empty()) { return }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// À appeler juste avant de changer la zone libre d'un écran.
pub fn note() {
    let pending = { let mut k = keeper(); if let Some(b) = &mut k.before { b.3 = Instant::now(); } k.before.is_some() };
    if pending { return }
    if let Some((p, cell)) = read_soon().filter(|p| !p.0.is_empty()) { keeper().before = Some((p, areas(), cell, Instant::now())); }
}

/// Windows repousse les icônes un peu après le changement : on insiste, puis on note le résultat.
fn settle(app: &AppHandle) {
    let mut wanted = Places::new();
    for _ in 0..6 {
        let Some((places, old, pitch)) = keeper().before.as_ref().map(|b| (b.0.clone(), b.1.clone(), b.2)) else { return };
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
    k.last = read().unwrap_or_default();
    k.kept = wanted.into_iter().filter(|(_, p)| outside(*p, cell, &now)).collect();
}

fn cell() -> (i32, i32) {
    let mut p = POINT::default();
    let ok = view().and_then(|v| unsafe { v.GetSpacing(&mut p) }).is_ok();
    if ok && p.x > 0 && p.y > 0 { (p.x, p.y) } else { (96, 104) }
}

/// Les icônes que Windows vient de repousser. Rien si c'est toi : un glisser, ou un tri qui en bouge d'autres.
fn pushed(kept: &Places, last: &Places, now: &Places, dragged: bool) -> Option<Places> {
    let moved: Vec<&String> = now.iter().filter(|(n, p)| last.get(*n).is_some_and(|l| l != *p)).map(|(n, _)| n).collect();
    if dragged || moved.is_empty() || !moved.iter().all(|n| kept.contains_key(*n)) { return None }
    Some(moved.into_iter().map(|n| (n.clone(), kept[n])).collect())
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
            // ponytail: relecture toutes les deux secondes, seulement s'il y a des icônes à garder
            None if turn % 8 == 0 && shell::is_active() && !keeper().kept.is_empty() => {
                let Ok(now) = read() else { continue };
                let mut k = keeper();
                if k.before.is_some() { continue }
                match pushed(&k.kept, &k.last, &now, clock() - DRAGGED.load(Ordering::Relaxed) < 4000) {
                    Some(back) => { let _ = put(&back); }
                    None => { k.kept.retain(|n, p| now.get(n) == Some(p)); k.last = now; }
                }
            }
            None => {}
        }
    }
}

/// Note les glisser : bouton gauche tenu en se déplaçant.
fn watch_drag() {
    let mut from: Option<(i32, i32)> = None;
    loop {
        std::thread::sleep(Duration::from_millis(40));
        let (mut p, down) = (POINT::default(), unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0);
        let _ = unsafe { GetCursorPos(&mut p) };
        match (down, from) {
            (true, None) => from = Some((p.x, p.y)),
            (true, Some(f)) if (p.x - f.0).abs() + (p.y - f.1).abs() > 8 => DRAGGED.store(clock(), Ordering::Relaxed),
            (false, _) => from = None,
            _ => {}
        }
    }
}

pub fn check_rules() {
    let all = |l: &[(&str, (i32, i32))]| l.iter().map(|(n, p)| (n.to_string(), *p)).collect::<Places>();
    let (windows, icynook) = (vec![((0, 0, 1920, 1080), (0, 0, 1920, 1032))], vec![((0, 0, 1920, 1080), (0, 28, 1920, 996))]);
    let (tight, cell) = ((96, 100), (96, 104));
    let start = all(&[("haut", (24, 2)), ("bas", (24, 902)), ("milieu", (600, 902))]);
    let on = moved(&start, (&windows, tight), (&icynook, cell));
    assert_eq!(on, all(&[("haut", (24, 30)), ("bas", (24, 966)), ("milieu", (600, 966))]));
    assert_eq!(moved(&on, (&icynook, cell), (&windows, tight)), start);
    assert!(!outside((24, 902), tight, &windows) && outside((24, 966), cell, &icynook) && !outside((24, 862), cell, &icynook));
    assert!(free("haut", (24, 134), &on, cell) && !free("haut", (24, 966), &on, cell) && !free("haut", (24, 30), &on, cell));
    let dock = [(460, 1000, 1460, 1080)];
    assert!(usable((24, 966), cell, &icynook, &dock) && !usable((600, 966), cell, &icynook, &dock));
    let (kept, back) = (all(&[("bas", (24, 966))]), all(&[("haut", (24, 30)), ("bas", (408, 862))]));
    let last = all(&[("haut", (24, 30)), ("bas", (24, 966))]);
    assert_eq!(pushed(&kept, &last, &back, false), Some(kept.clone()));
    assert_eq!(pushed(&kept, &last, &back, true), None);
    assert_eq!(pushed(&kept, &last, &all(&[("haut", (120, 30)), ("bas", (408, 862))]), false), None);
}
