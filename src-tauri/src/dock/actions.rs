//! What the pages ask for: clicks, menus, panels, changes of settings.
use super::*;
use super::glass::{self, Pane};

/// The page gives its glass panes and clickable zones, in physical pixels inside its window.
/// `raise`: it has an open menu, which goes over the dock.
#[tauri::command]
pub fn place(app: AppHandle, win: WebviewWindow, panes: Vec<Pane>, zones: Vec<Rect>, raise: Option<bool>) -> Result<(), String> {
    let o = win.outer_position().map_err(|e| e.to_string())?;
    let icons = win.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let zones = zones.into_iter().map(|r| (o.x + r.0, o.y + r.1, r.2, r.3)).collect();
    let below = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        s.hit.insert(win.label().into(), zones);
        // Side by side, the glass of the bar goes under the icons of the dock as well.
        s.screens.iter().find(|x| x.bar == win.label() && s.cfg.dock(&x.id).together()).and_then(|x| s.spots.get(&x.label)).map(|d| d.0)
    };
    let label = win.label().to_owned();
    if label.starts_with(WIDGETS) { return Ok(()) } // no glass so low
    win.run_on_main_thread(move || {
        if raise == Some(true) && below.is_none() { apps::raise(icons) }
        if let Err(e) = glass::place(&label, icons, below, (o.x, o.y), &panes) { eprintln!("glass: {e}") }
    }).map_err(|e| e.to_string())
}

pub fn find(app: &AppHandle, label: &str, key: &str) -> Result<Item, String> {
    app.state::<Docks>().get().items.get(label).and_then(|l| l.iter().find(|i| i.key == key)).cloned().ok_or_else(|| "unknown icon".into())
}

#[tauri::command]
pub async fn icon(app: AppHandle, win: WebviewWindow, key: String) -> Result<Response, String> {
    // The page can only ask for the icon of an item of its own dock.
    let i = find(&app, win.label(), &key)?;
    // An application kept by its program has its path as key.
    apps::icon(&i.launch, if i.kind == "app" { &i.key } else { &i.launch }).map(Response::new)
}

/// The badge an application of this dock drew, as RGBA.
#[tauri::command]
pub async fn badge_picture(app: AppHandle, win: WebviewWindow, key: String) -> Result<Response, String> {
    let i = find(&app, win.label(), &key)?;
    overlay::picture(&i.windows).map(Response::new).ok_or_else(|| "no badge".into())
}

/// A click in the dock or in its menu.
#[tauri::command]
pub fn act(app: AppHandle, win: WebviewWindow, key: String, action: String) -> Result<(), String> {
    let mut i = find(&app, win.label(), &key)?;
    let near = win.hwnd().map_or(0, |h| h.0 as isize);
    // Open on the other screen: that one comes back.
    if action == "open" && i.windows.is_empty() && matches!(i.kind, "folder" | "trash") {
        i.windows = app.state::<Docks>().get().open_on(&key);
        if !i.windows.is_empty() { let open = apps::windows(); i.windows.retain(|h| open.iter().any(|w| w.hwnd == *h)) }
    }
    // An application open on another screen is shown where it is, not started a second time.
    if action == "open" && i.windows.is_empty() { i.windows = std::mem::take(&mut i.elsewhere) }
    match (i.kind, action.as_str()) {
        ("icy", _) => return crate::dock::bar::bar_action(app, win, if action == "open" { "settings".into() } else { action }),
        ("search", _) => { crate::panels::launcher::open(&app, "search"); }
        ("music", "open") => { tauri::async_runtime::spawn(crate::panels::music::music_action("toggle".into(), None)); }
        ("music", "next" | "previous") => { tauri::async_runtime::spawn(crate::panels::music::music_action(action, None)); }
        ("app" | "folder" | "trash", "open") if !i.windows.is_empty() => {
            // Like the Windows taskbar: bring to front, minimise, or go to the next one if there are several.
            if !i.windows.contains(&apps::foreground()) { apps::focus(i.windows[0]) }
            else if i.windows.len() == 1 { apps::minimize(i.windows[0]) }
            else { apps::focus(*i.windows.last().unwrap()) }
        }
        // Its own menu, with what it offers. Unknown to us: the icons of Windows, where it is a right click away.
        ("app", "menu") => { apps::focus(near); if !crate::shell::tray::menu(&i.key) { peek(&app) } }
        // From the notification icons: the window if there is one, otherwise starting it again brings it back.
        ("app", "show") => {
            let open = apps::windows().into_iter().find(|w| apps::stable_exe(&w.exe).eq_ignore_ascii_case(&i.key)).map(|w| w.hwnd);
            if let Some(h) = open { apps::focus(h) } else { std::thread::spawn(move || if let Err(e) = apps::launch(&i.launch) { warn(format!("{} : {e}", i.name)) }); }
        }
        (_, "open") | ("app" | "folder", "new") => {
            let again = i.kind == "folder" && action == "new";
            std::thread::spawn(move || if let Err(e) = if i.kind == "app" && i.key != EXPLORER { apps::launch(&i.launch) } else { apps::launch_folder(&i.launch, near, again) } { warn(format!("{} : {e}", i.name)) });
        }
        ("app" | "folder" | "trash", "close") => i.windows.iter().for_each(|&h| apps::close(h)),
        ("trash", "empty") => { std::thread::spawn(apps::empty_trash); }
        ("trash", "remove") => change(&app, |c, id| c.apps_mut(id).trash = false, &win),
        ("app", "pin" | "unpin") if key == EXPLORER => change(&app, move |c, id| c.apps_mut(id).explorer = action == "pin", &win),
        ("folder", "remove") => change(&app, move |c, id| c.apps_mut(id).folders.retain(|d| *d != key), &win),
        ("app", "pin") if !i.pinned => {
            let pin = Pin { name: i.name, launch: i.launch, exe: i.key };
            change(&app, move |c, id| c.apps_mut(id).pins.push(pin), &win)
        }
        ("app", "hide") => change(&app, move |c, id| {
            let list = &mut c.dock_mut(id).hide_over;
            match list.iter().position(|k| *k == key) { Some(n) => { list.remove(n); } None => list.push(key) }
        }, &win),
        ("app", "unpin") => change(&app, move |c, id| c.apps_mut(id).pins.retain(|p| p.exe != key), &win),
        _ => return Err("unknown action".into()),
    }
    Ok(())
}

/// An icon or the line was dragged: `keys` is the dock as it is now. An application that was only open stays.
#[tauri::command]
pub fn reorder(app: AppHandle, win: WebviewWindow, keys: Vec<String>, moved: String) {
    let item = find(&app, win.label(), &moved).ok().filter(|i| i.kind == "app");
    change(&app, move |c, id| {
        if let Some(i) = item {
            let d = c.apps_mut(id);
            if i.key == EXPLORER { d.explorer = true } else if !i.pinned { d.pins.push(Pin { name: i.name, launch: i.launch, exe: i.key }) }
        }
        rearrange(c, id, keys);
    }, &win);
}

/// The new order of one dock. Kept applications and folders follow it too, for the other lists that show them.
pub fn rearrange(c: &mut Config, screen: &str, keys: Vec<String>) {
    let rank = |k: &str| keys.iter().position(|o| o == k).unwrap_or(usize::MAX);
    let d = c.apps_mut(screen);
    d.pins.sort_by_key(|p| rank(&p.exe));
    d.folders.sort_by_key(|f| rank(f));
    let d = c.dock_mut(screen);
    d.arrangement = config::arranged(&d.arrangement, keys);
}

/// Applications and folders dropped on a dock: they stay there.
pub fn dropped(app: &AppHandle, label: &str, paths: &[std::path::PathBuf]) {
    apps::com();
    let Some(win) = app.get_webview_window(label) else { return };
    let (folders, files): (Vec<_>, Vec<_>) = paths.iter().partition(|p| p.is_dir());
    let folders: Vec<String> = folders.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let pins: Vec<Pin> = files.iter().filter_map(|p| apps::pin_of(p)).collect();
    change(app, move |c, id| {
        let d = c.apps_mut(id);
        for f in folders { if !d.folders.contains(&f) { d.folders.push(f) } }
        for p in pins { if p.exe.eq_ignore_ascii_case(EXPLORER) { d.explorer = true } else if !d.pins.iter().any(|o| o.exe.eq_ignore_ascii_case(&p.exe)) { d.pins.push(p) } }
        c.sanitize();
    }, &win);
}

/// The front-most application of the screen of this bar, and its window.
pub fn front(app: &AppHandle, bar: &str) -> Option<(Item, isize)> {
    let docks = app.state::<Docks>();
    let s = docks.get();
    let h = *s.front.get(bar)?;
    let dock = &s.screens.iter().find(|x| x.bar == bar)?.label;
    Some((s.items.get(dock)?.iter().find(|i| i.windows.contains(&h))?.clone(), h))
}

/// A panel opens or closes on this bar.
pub fn set_panel(app: &AppHandle, bar: &str, on: bool) {
    let (changed, shrink, left) = {
        let d = app.state::<Docks>();
        let mut s = d.get();
        let changed = if on { s.panels.insert(bar.into()) } else { s.panels.remove(bar) };
        let shrink = !on && s.stretched.remove(bar);
        let mine = s.screens.iter().any(|x| x.bar == bar && s.over.as_ref().is_some_and(|(l, _)| *l == x.label));
        if !on && mine { s.over = None }
        (changed, shrink, !on && mine)
    };
    if changed || shrink || left { let (h, bar) = (app.clone(), bar.to_owned()); let _ = app.run_on_main_thread(move || { if shrink { resize_bar(&h, &bar) } show(&h) }); }
}

/// Shows the dock and the bar of a screen over its full screen application, until the panel closes.
/// Exclusive full screen: the panel takes the keyboard, and the game steps back by itself.
pub fn call_over(app: &AppHandle, label: &str) {
    app.state::<Docks>().get().over = Some((label.into(), Instant::now()));
    let (h, label) = (app.clone(), label.to_owned());
    let _ = app.run_on_main_thread(move || {
        show(&h);
        let bar = h.state::<Docks>().get().screens.iter().find(|x| x.label == label).map(|x| x.bar.clone());
        for w in [Some(label), bar].iter().flatten().filter_map(|l| h.get_webview_window(l)) {
            if let Ok(hwnd) = w.hwnd() { apps::raise(hwnd.0 as isize) }
            let _ = w.eval("window.reposition && reposition()"); // the glass comes up with its icons
        }
    });
}

/// Opens a panel of the bar from the dock or from the desktop, where it was asked for. In pixels of the
/// page that asks: `at`, the middle of the icon; `top`, the field of the desktop.
#[tauri::command]
pub fn summon(app: AppHandle, win: WebviewWindow, panel: String, at: Option<f64>, top: Option<f64>) -> Result<(), String> {
    if !["search", "music", "net", "display", "sound", "date", "background"].contains(&panel.as_str()) { return Err("unknown panel".into()) }
    let (bar, anchor) = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        let desktop = win.label().starts_with(WIDGETS);
        let label = win.label().replacen(WIDGETS, "dock-", 1);
        let screen = s.screens.iter().find(|x| x.label == label).ok_or("unknown screen")?.clone();
        let cfg = s.cfg.dock(&screen.id);
        let anchor = if desktop {
            serde_json::json!({ "at": screen.rect.2 as f64 / screen.scale / 2.0, "edge": "top", "off": screen.rect.3 as f64 / screen.scale / 6.0 + top.unwrap_or(0.0) })
        } else {
            let up = cfg.position == Position::Top;
            let under = if up && cfg.bar && !cfg.low() { cfg.bar_band() } else { 0 };
            let at = at.filter(|_| matches!(cfg.position, Position::Top | Position::Bottom));
            serde_json::json!({ "at": at, "edge": if up { "top" } else { "bottom" }, "off": cfg.size + 2 * cfg.padding + 2 * MARGIN as u32 + under })
        };
        s.stretched.insert(screen.bar.clone());
        (screen.bar, anchor)
    };
    let h = app.clone();
    app.run_on_main_thread(move || {
        resize_bar(&h, &bar);
        if let Some(w) = h.get_webview_window(&bar) { let _ = w.eval(format!("window.summon && summon('{panel}', {anchor})")); }
    }).map_err(|e| e.to_string())
}

/// Gives the Windows taskbar back for a moment, in place of the main dock. On the main thread.
pub fn peek(app: &AppHandle) {
    let Some(h) = shell::peek() else { return };
    show(app);
    apps::focus(h as isize);
}

/// Changes the settings from a dock or a bar. `edit` receives the screen concerned.
pub fn change(app: &AppHandle, edit: impl FnOnce(&mut Config, &str), win: &WebviewWindow) {
    let id = app.state::<Docks>().get().screens.iter().find(|x| x.label == win.label() || x.bar == win.label()).map(|x| x.id.clone());
    let Some(id) = id else { return };
    let _ = update(app, |c| { edit(c, &id); Ok(()) });
}

/// Changes the settings, saves and applies them. A refusal changes nothing.
pub fn update(app: &AppHandle, edit: impl FnOnce(&mut Config) -> Result<(), String>) -> Result<(), String> {
    let (saved, theme) = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        let mut next = s.cfg.clone();
        edit(&mut next)?;
        // The applications of the main screen become those of every dock. Each keeps its own for later.
        if let Some(main) = s.screens.iter().find(|x| (x.rect.0, x.rect.1) == (0, 0)).filter(|_| next.same_apps && !s.cfg.same_apps) {
            for x in &s.screens { next.keep(&x.id) }
            let from = s.cfg.dock(&main.id);
            (next.shared.pins, next.shared.folders) = (from.pins.clone(), from.folders.clone());
            (next.shared.explorer, next.shared.trash) = (from.explorer, from.trash);
        }
        s.cfg = next;
        (s.cfg.save(), s.cfg.theme)
    };
    if let Err(e) = saved { warn(format!("{}\n{e}", i18n::t("Setting applied but not saved."))) }
    if let Some(w) = app.get_webview_window(settings::LABEL) { let _ = w.set_theme(Some(settings::window_theme(theme))); }
    // Later, from the event loop: a page is waiting for this answer, and creating a window meanwhile would freeze everything.
    let h = app.clone();
    std::thread::spawn(move || { let g = h.clone(); let _ = h.run_on_main_thread(move || apply(&g)); });
    refresh(app);
    Ok(())
}

/// True once after each update, to show what is new.
pub fn first_run_of_version(app: &AppHandle) -> bool {
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let me = app.package_info().version.to_string();
    if s.cfg.seen_version == me { return false }
    s.cfg.came_from = mem::replace(&mut s.cfg.seen_version, me);
    s.cfg.save().is_ok()
}

/// A hidden dock has just come back, or left.
#[tauri::command]
pub fn dock_shown(app: AppHandle, win: WebviewWindow, shown: bool) {
    let moves = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        let label = win.label().to_owned();
        let changed = if shown { s.out.insert(label) } else { s.out.remove(&label) };
        changed && s.screens.iter().any(|x| x.label == win.label() && !s.cfg.dock(&x.id).overlay)
    };
    if moves { let h = app.clone(); let _ = app.run_on_main_thread(move || apply(&h)); }
}
