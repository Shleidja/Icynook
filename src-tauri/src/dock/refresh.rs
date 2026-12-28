//! Reads the open windows again, decides what shows, and tells the pages.
use super::*;

/// What every page knows about the looks.
pub fn look(c: &Config) -> serde_json::Value {
    let mut icy = serde_json::json!(c.icy);
    icy["weather"] = crate::panels::weather::now().map_or("", |n| n.sky).into();
    serde_json::json!({ "theme": c.theme, "material": c.material, "accent": c.accent, "symbols": c.symbols, "motion": c.motion, "language": i18n::choose(c.language), "icy": icy, "emergency": shell::EMERGENCY.get().unwrap_or(&'M') })
}

/// The front-most window of a screen covers it: the dock goes away, even when clicking on the other screen.
/// Also for every screen covered by the window in front, listed in the taskbar or not.
/// Before everything else, which may be slow while a game starts.
pub(super) fn hide_behind_full(app: &AppHandle, wins: &[apps::Win], front: isize) {
    let over = apps::full_front(front);
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let next: HashSet<String> = s.screens.iter()
        .filter(|sc| wins.iter().find(|w| w.screen == sc.device).is_some_and(|w| w.full) || over.is_some_and(|w| apps::covers_screen(w, sc.rect)))
        .map(|sc| sc.label.clone()).collect();
    let under: HashSet<String> = s.screens.iter()
        .filter(|sc| {
            let chosen = &s.cfg.dock(&sc.id).hide_over;
            wins.iter().find(|w| w.screen == sc.device && !w.minimized)
                .is_some_and(|w| chosen.iter().any(|k| apps::same_app(k, &w.exe)) && apps::is_maximized(w.hwnd))
        })
        .map(|sc| sc.label.clone()).collect();
    if next == s.full && under == s.under { return }
    // These give their room back, or take it again.
    let moved: Vec<Screen> = s.screens.iter().filter(|sc| under.contains(&sc.label) != s.under.contains(&sc.label)).cloned().collect();
    (s.full, s.under) = (next, under);
    drop(s);
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        for s in &moved { if let Err(e) = place_dock(&h, s) { eprintln!("screen {}: {e}", s.device) } }
        show(&h)
    });
}

/// Finds the name of applications never seen, without holding the lock: reading a large program takes time.
pub(super) fn name_new(app: &AppHandle, wins: &[apps::Win]) {
    let docks = app.state::<Docks>();
    let keys: HashSet<String> = wins.iter().map(|w| apps::stable_exe(&w.exe)).collect();
    let new: Vec<String> = { let s = docks.get(); keys.into_iter().filter(|k| !s.names.contains_key(k)).collect() };
    for k in new {
        let name = apps::name_of(&k);
        docks.get().names.insert(k, name);
    }
}

/// Reads the open windows again and tells the pages concerned.
pub fn refresh(app: &AppHandle) {
    let (wins, front) = (apps::windows(), apps::foreground());
    hide_behind_full(app, &wins, front);
    back_to_full(app, &wins, front);
    app.state::<Docks>().get().explorer_open = wins.iter().any(|w| w.exe.eq_ignore_ascii_case(EXPLORER));
    if app.state::<Docks>().get().unseen() { return }
    name_new(app, &wins);
    let mut send = vec![];
    let mut moved = vec![];
    {
        let docks = app.state::<Docks>();
        let mut guard = docks.get();
        let s = &mut *guard;
        let update = s.update.available.as_ref().map(|f| &f.version);
        let on = shell::is_active();
        for sc in &s.screens {
            let mut list = items(&s.cfg, sc, &wins, front, s.status.music.as_ref(), &mut s.names, |f| showing(&s.shown, &s.places, f));
            badge(&mut list, s.cfg.dock(&sc.id).badges, &s.status.marks);
            let mut cfg = serde_json::to_value(s.cfg.dock(&sc.id)).unwrap_or_default();
            if let Some(c) = cfg.as_object_mut() { c.remove("pins"); c.remove("folders"); c.remove("arrangement"); c.remove("hide_over"); }
            let mut filled = wins.iter().any(|w| w.screen == sc.device && !w.minimized && apps::is_maximized(w.hwnd));
            let json = serde_json::json!({ "cfg": cfg, "look": look(&s.cfg), "outlined": s.edited.contains(&sc.id), "filled": filled, "items": list, "update": update, "status": s.status }).to_string();
            // The front-most application of this screen, even when working on the other one.
            let top = wins.iter().find(|w| w.screen == sc.device && !w.minimized).map(|w| w.hwnd);
            let fit = top.filter(|&h| on && s.cfg.dock(&sc.id).fuses() && apps::is_maximized(h)).and_then(|h| wins.iter().find(|w| w.hwnd == h)).and_then(|w| title_bar(&w.exe));
            let old = match fit { Some(f) => s.fused.insert(sc.bar.clone(), f), None => s.fused.remove(&sc.bar) };
            if old.is_some() != fit.is_some() { moved.push(sc.clone()) }
            // The glass must not stretch over the title bar it shares.
            filled &= fit.is_none();
            let front_name = top.and_then(|h| list.iter().find(|i| i.windows.contains(&h))).map(|i| (i.name.clone(), i.windows.len()));
            match top { Some(h) => { s.front.insert(sc.bar.clone(), h); } None => { s.front.remove(&sc.bar); } }
            let bar = serde_json::json!({
                "app": front_name.as_ref().map(|a| &a.0), "windows": front_name.as_ref().map_or(0, |a| a.1),
                "maximized": top.is_some_and(apps::is_maximized), "active": top == Some(front), "filled": filled, "fuse": fit,
                "cfg": cfg, "look": look(&s.cfg), "status": s.status, "update": update,
                "over": s.over.as_ref().is_some_and(|(l, _)| *l == sc.label),
            }).to_string();
            s.items.insert(sc.label.clone(), list);
            let widgets = serde_json::json!({ "cfg": cfg, "look": look(&s.cfg), "music": s.status.music }).to_string();
            for (label, json) in [(&sc.label, json), (&sc.bar, bar), (&sc.label.replacen("dock-", WIDGETS, 1), widgets)] {
                if s.sent.get(label) != Some(&json) { send.push((label.clone(), json.clone())); s.sent.insert(label.clone(), json); }
            }
        }
    }
    if !moved.is_empty() {
        let h = app.clone();
        // The dock after the bar: at the bottom of the screen they give their room back in this order.
        let _ = app.run_on_main_thread(move || for s in &moved {
            if let Err(e) = place_bar(&h, s).and_then(|_| place_dock(&h, s)) { eprintln!("screen {}: {e}", s.device) }
        });
    }
    for (label, json) in send {
        if let Some(w) = app.get_webview_window(&label) { let _ = w.eval(format!("window.setState && setState({json})")); }
    }
    settings::push(app);
}

/// The page is loaded: send it everything again.
#[tauri::command]
pub async fn ready(app: AppHandle, win: WebviewWindow) {
    app.state::<Docks>().get().sent.remove(win.label());
    refresh(&app);
}

/// Asks Explorer what its windows show.
pub(super) fn read_folders(app: &AppHandle) {
    let docks = app.state::<Docks>();
    let new: Vec<String> = {
        let s = docks.get();
        let all = s.cfg.screens.values().chain(Some(&s.cfg.shared)).flat_map(|d| d.folders.iter().map(String::as_str)).chain([TRASH]);
        all.filter(|f| !s.places.contains_key(*f)).map(str::to_owned).collect()
    };
    for f in new { let place = apps::place_of(&f).unwrap_or_default(); docks.get().places.insert(f, place); }
    let open = docks.get().explorer_open;
    let shown = if open { apps::shown_folders() } else { HashMap::new() };
    docks.get().shown = shown;
}

/// The application is in front again, and the panel did not notice: a safety net.
pub(super) fn back_to_full(app: &AppHandle, wins: &[apps::Win], front: isize) {
    let bar = {
        let docks = app.state::<Docks>();
        let s = docks.get();
        let Some((label, since)) = &s.over else { return };
        let covered = s.under.contains(label);
        if since.elapsed() < Duration::from_secs(2) || !wins.iter().any(|w| w.hwnd == front && (w.full || covered && apps::is_maximized(front))) { return }
        s.screens.iter().find(|x| x.label == *label).map(|x| x.bar.clone())
    };
    let Some(bar) = bar else { app.state::<Docks>().get().over = None; return };
    if let Some(w) = app.get_webview_window(&bar) { let _ = w.eval("window.dismiss && dismiss()"); }
    set_panel(app, &bar, false);
}
