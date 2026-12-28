//! The screens, and the windows of the dock, the bar and the desktop on each.
use super::*;
use super::glass;

/// The title bar of an application the top bar moves into, in logical pixels: its height, then what it keeps
/// for itself: from the left edge, on each side of the middle, and from the right edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Fit { pub(super) height: u32, pub(super) left: u32, pub(super) middle: u32, pub(super) right: u32 }

// ponytail: measured by hand on screenshots at 100 %; read the real buttons (UI Automation) if updates move them.
pub(super) fn title_bar(exe: &str) -> Option<Fit> {
    let (height, left, middle, right) = match exe.rsplit('\\').next()?.to_ascii_lowercase().as_str() {
        "discord.exe" => (32, 75, 200, 235),
        "spotify.exe" => (64, 215, 275, 290),
        "systemsettings.exe" => (48, 125, 270, 150),
        _ => return None,
    };
    Some(Fit { height, left, middle, right })
}

#[derive(Clone, PartialEq)]
pub struct Screen { pub id: String, pub(super) device: String, pub label: String, pub bar: String, pub rect: Rect, pub scale: f64 }

impl Screen {
    /// "Screen 1", with the number Windows gives it.
    pub fn name(&self) -> String { format!("{} {}", i18n::t("Screen"), self.device.trim_start_matches(|c: char| !c.is_ascii_digit())) }
}

/// Hardware id of the screen: it does not change when Windows renumbers.
pub(super) fn hardware_id(device: &str) -> String {
    let mut d: DISPLAY_DEVICEW = unsafe { mem::zeroed() };
    d.cb = mem::size_of::<DISPLAY_DEVICEW>() as u32;
    unsafe { EnumDisplayDevicesW(shell::wide(device).as_ptr(), 0, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) };
    let id = String::from_utf16_lossy(&d.DeviceID[..d.DeviceID.iter().position(|&c| c == 0).unwrap_or(0)]);
    if id.is_empty() { device.into() } else { id }
}

pub(super) fn screens(app: &AppHandle) -> Vec<Screen> {
    app.available_monitors().unwrap_or_default().iter().map(|m| {
        let device = m.name().cloned().unwrap_or_default();
        let id = hardware_id(&device);
        let short: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
        let (p, s) = (m.position(), m.size());
        Screen { id, device, label: format!("dock-{short}"), bar: format!("bar-{short}"), rect: (p.x, p.y, s.width as i32, s.height as i32), scale: m.scale_factor() }
    }).collect()
}

/// Brings the docks in line with the screens, the settings and the mode. On the main thread.
pub fn apply(app: &AppHandle) {
    let (now, docks) = (screens(app), app.state::<Docks>());
    // Screens asleep: Windows sometimes reports none. Wait for them to come back.
    if now.is_empty() { return }
    let gone: Vec<Screen> = {
        let mut s = docks.get();
        let old = mem::replace(&mut s.screens, now.clone());
        // The main screen, or the one it replaces: a laptop closed on its dock, another cable.
        let at_zero = |l: &[Screen]| l.iter().find(|x| (x.rect.0, x.rect.1) == (0, 0)).map(|x| x.id.clone()).unwrap_or_default();
        let main = Some(at_zero(&now)).filter(|id| old.iter().any(|o| o.id == *id)).unwrap_or_else(|| at_zero(&old));
        let mut news = false;
        for n in &now {
            // Those there from the start get the shared settings, as before.
            if old.is_empty() || old.iter().any(|o| o.id == n.id) { s.cfg.keep(&n.id) } else { news |= s.cfg.welcome(&n.id, &main) }
        }
        if news { let _ = s.cfg.save(); }
        old.into_iter().filter(|o| !now.iter().any(|n| n.label == o.label)).collect()
    };
    for label in gone.into_iter().flat_map(|s| [s.label, s.bar]) {
        glass::remove(&label);
        if let Some(w) = app.get_webview_window(&label.replacen("dock-", WIDGETS, 1)).filter(|_| label.starts_with("dock-")) { let _ = w.destroy(); }
        if let Some(w) = app.get_webview_window(&label) { let _ = w.destroy(); }
        let mut st = docks.get();
        st.hit.remove(&label);
        st.fused.remove(&label);
        st.edges.remove(&label);
        st.out.remove(&label);
        st.sent.remove(&label);
        st.items.remove(&label);
        st.spots.remove(&label);
        st.reserved.remove(&label);
        st.front.remove(&label);
    }
    for s in &now {
        if let Err(e) = place_bar(app, s).and_then(|_| place_dock(app, s)).and_then(|_| place_widgets(app, s)) { eprintln!("screen {}: {e}", s.device) }
    }
    show(app);
    let icons = docks.get().cfg.desktop_icons;
    shell::show_desk(icons);
}

/// A transparent window along a screen edge, with the space it reserves.
pub(super) struct Surface<'a> { label: &'a str, page: &'a str, window: Rect, reserve: Option<(u32, Rect)> }

pub(super) fn place_bar(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let cfg = app.state::<Docks>().get().cfg.dock(&s.id).clone();
    let on = shell::is_active() && cfg.bar;
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let (x, y, w, h) = s.rect;
    let window = bar_window(&app.state::<Docks>().get(), s);
    if !cfg.low() {
        let top = (ABE_TOP, (x, y, x + w, y + px(cfg.bar_band() as i32)));
        let held = {
            let docks = app.state::<Docks>();
            let mut d = docks.get();
            d.edges.remove(&s.bar);
            if on && !d.fused.contains_key(&s.bar) && d.reserved.get(&s.bar) != Some(&top) { d.reserved.remove(&s.label) } else { None }
        };
        // The bar comes first: a dock at the top gives its room back, and takes the one under the bar just after.
        if let Some(owner) = held.and_then(|_| glass::hwnd(&s.label)) { desktop::note(); shell::release(owner) }
        // In the title bar of an application, the bar keeps no room: the application goes up to the edge.
        let fused = app.state::<Docks>().get().fused.contains_key(&s.bar);
        return settle(app, Surface {
            label: &s.bar, page: "bar.html", window,
            reserve: (on && !fused).then_some(top),
        });
    }
    let (near, up) = (px(cfg.reach as i32), cfg.up());
    {
        let docks = app.state::<Docks>();
        let mut d = docks.get();
        if cfg.auto_hide { d.edges.insert(s.bar.clone(), (x, if up { y } else { y + h - near }, w, near)); } else { d.edges.remove(&s.bar); }
    }
    settle(app, Surface {
        label: &s.bar, page: "bar.html", window,
        // Beside the dock, the dock already keeps the room.
        reserve: (on && !cfg.together() && !cfg.auto_hide).then_some((ABE_BOTTOM, (x, y + h - px((cfg.size + 2 * cfg.padding) as i32 + 2 * MARGIN), x + w, y + h))),
    })
}

/// The window of a bar: along its edge, or the whole screen for a panel that may open anywhere.
pub(super) fn bar_window(st: &State, s: &Screen) -> Rect {
    let cfg = st.cfg.dock(&s.id);
    let ((x, y, w, h), band) = (s.rect, ((BAR_BAND as f64 * s.scale).round() as i32).min(s.rect.3));
    // One pixel short: Windows would take it for a full screen application.
    if st.stretched.contains(&s.bar) { (x, y, w, h - 1) } else if cfg.low() && !cfg.up() { (x, y + h - band, w, band) } else { (x, y, w, band) }
}

/// Moves the window of a bar after `stretched` changed. On the main thread.
pub(super) fn resize_bar(app: &AppHandle, bar: &str) {
    let docks = app.state::<Docks>();
    let Some(win) = app.get_webview_window(bar) else { return };
    let rect = { let mut st = docks.get(); let Some(s) = st.screens.iter().find(|x| x.bar == bar) else { return };
        let r = bar_window(&st, s); if let Some(spot) = st.spots.get_mut(bar) { (spot.1, spot.2) = (r.0, r.1) } r };
    let _ = win.set_position(PhysicalPosition::new(rect.0, rect.1));
    let _ = win.set_size(PhysicalSize::new(rect.2 as u32, rect.3 as u32));
}

pub(super) fn place_dock(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let cfg = app.state::<Docks>().get().cfg.dock(&s.id).clone();
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let ((x, y, w, h), band) = (s.rect, px(BAND));
    let t = px((cfg.size + 2 * cfg.padding) as i32 + 2 * MARGIN);
    // Under a bar at the top, not over it.
    let under = if cfg.bar && !cfg.low() { px(cfg.bar_band() as i32) } else { 0 };
    let (window, reserve) = match cfg.position {
        Position::Top => ((x, y + under, w, band), (ABE_TOP, (x, y + under, x + w, y + under + t))),
        Position::Bottom => ((x, y + h - band, w, band), (ABE_BOTTOM, (x, y + h - t, x + w, y + h))),
        Position::Left => ((x, y, band, h), (ABE_LEFT, (x, y, x + t, y + h))),
        Position::Right => ((x + w - band, y, band, h), (ABE_RIGHT, (x + w - t, y, x + w, y + h))),
    };
    let near = px(cfg.reach as i32);
    let (out, under) = {
        let docks = app.state::<Docks>();
        let mut st = docks.get();
        if cfg.auto_hide && cfg.dock {
            st.edges.insert(s.label.clone(), match cfg.position {
                Position::Top => (x, y + under, w, near),
                Position::Bottom => (x, y + h - near, w, near),
                Position::Left => (x, y, near, h),
                Position::Right => (x + w - near, y, near, h),
            });
        } else { st.edges.remove(&s.label); }
        (st.out.contains(&s.label), st.under.contains(&s.label))
    };
    // Hidden, the dock only holds its place when it is back and windows are meant to make room.
    settle(app, Surface {
        label: &s.label, page: "dock.html", window,
        reserve: (shell::is_active() && cfg.dock && !under && (!cfg.auto_hide || out && !cfg.overlay)).then_some(reserve),
    })
}

/// The search and the music laid on the desktop, under every window. The window only exists if asked.
pub(super) fn place_widgets(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let label = s.label.replacen("dock-", WIDGETS, 1);
    let wanted = { let d = app.state::<Docks>(); let d = d.get(); let c = d.cfg.dock(&s.id); shell::is_active() && [c.search, c.music].contains(&Place::Desktop) };
    let win = match app.get_webview_window(&label) {
        Some(w) if !wanted => {
            { let d = app.state::<Docks>(); let mut d = d.get(); d.hit.remove(&label); d.sent.remove(&label); }
            return w.destroy();
        }
        None if !wanted => return Ok(()),
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, &label, WebviewUrl::App("widgets.html".into()))
            .title("").additional_browser_args(crate::BROWSER_ARGS).decorations(false).transparent(true).no_redirection_bitmap(true).shadow(false)
            .always_on_bottom(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible(false)
            .build()?,
    };
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let ((x, y, w, h), size) = (s.rect, (px(640), px(300)));
    win.set_position(PhysicalPosition::new(x + (w - size.0) / 2, y + h / 6))?;
    win.set_size(PhysicalSize::new(size.0 as u32, size.1 as u32))?;
    win.set_ignore_cursor_events(true)?;
    win.show()
}

pub(super) fn settle(app: &AppHandle, s: Surface) -> tauri::Result<()> {
    let win = match app.get_webview_window(s.label) {
        Some(w) => w,
        None => {
            let w = WebviewWindowBuilder::new(app, s.label, WebviewUrl::App(s.page.into()))
                // Without a title, screenshot tools do not offer this mostly invisible window.
                .title("").additional_browser_args(crate::BROWSER_ARGS).decorations(false).transparent(true).no_redirection_bitmap(true).shadow(false)
                .always_on_top(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible(false)
                .build()?;
            glass::frameless(w.hwnd()?.0);
            w
        }
    };
    if s.page == "dock.html" && !app.state::<Docks>().get().spots.contains_key(s.label) {
        let (h, label) = (app.clone(), s.label.to_owned());
        win.on_window_event(move |e| if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = e {
            let (h, label, paths) = (h.clone(), label.clone(), paths.clone());
            std::thread::spawn(move || dropped(&h, &label, &paths));
        });
    }
    let (x, y, w, h) = s.window;
    // Twice: Windows may adjust the size when changing screen.
    for _ in 0..2 {
        win.set_position(PhysicalPosition::new(x, y))?;
        win.set_size(PhysicalSize::new(w as u32, h as u32))?;
    }
    win.set_ignore_cursor_events(true)?;
    let docks = app.state::<Docks>();
    let hwnd = win.hwnd()?.0 as isize;
    docks.get().spots.insert(s.label.into(), (hwnd, x, y));
    let dark = docks.get().cfg.theme == Theme::Dark;
    // The dock stays usable without glass: report it and carry on.
    if let Err(e) = glass::prepare(s.label, dark) { eprintln!("glass: {e}") }
    if let Some(owner) = glass::hwnd(s.label) {
        // Only on change: every reservation moves the windows of the screen.
        let old = match s.reserve {
            Some(r) => docks.get().reserved.insert(s.label.into(), r),
            None => docks.get().reserved.remove(s.label),
        };
        match s.reserve {
            Some((edge, r)) if old != s.reserve => { desktop::note(); shell::reserve(owner, edge, RECT { left: r.0, top: r.1, right: r.2, bottom: r.3 }) }
            None => { if old.is_some() { desktop::note() } shell::release(owner) }
            _ => {}
        }
    }
    let _ = win.eval("window.reposition && reposition()"); // the glass follows the window
    Ok(())
}

/// Shows docks and bars if they should be: mode on, enabled, no full screen in front.
/// The dock of the main screen also makes room for the Windows taskbar when asked.
pub(super) fn show(app: &AppHandle) {
    let active = shell::is_active();
    let wanted: Vec<(String, bool)> = {
        let s = app.state::<Docks>();
        let s = s.get();
        let peek = active && shell::peeking().is_some();
        s.screens.iter().flat_map(|x| {
            let over = s.over.as_ref().is_some_and(|(l, _)| *l == x.label);
            let (cfg, free) = (s.cfg.dock(&x.id), active && (over || !s.full.contains(&x.label)));
            let main = (x.rect.0, x.rect.1) == (0, 0); // the main screen is always at the origin
            [(x.label.clone(), free && cfg.dock && !(peek && main) && (over || !s.under.contains(&x.label))), (x.bar.clone(), free && (cfg.bar || s.panels.contains(&x.bar)))]
        }).collect()
    };
    for (label, on) in wanted {
        if let Some(w) = app.get_webview_window(&label) { let _ = if on { w.show() } else { w.hide() }; }
        glass::show(&label, on);
    }
}

/// Does the work area still leave out this reserved band? Both are left, top, right, bottom.
pub(super) fn room_kept(edge: u32, band: Rect, work: Rect) -> bool {
    match edge { ABE_LEFT => work.0 >= band.2, ABE_TOP => work.1 >= band.3, ABE_RIGHT => work.2 <= band.0, _ => work.3 <= band.1 }
}

/// Windows can drop the room of a dock or a bar while running, and maximised windows then go under it.
pub(super) fn room_lost(st: &State) -> Vec<String> {
    st.reserved.iter().filter(|(_, &(edge, band))| shell::work_area(band).is_some_and(|work| !room_kept(edge, band, work))).map(|(l, _)| l.clone()).collect()
}

/// Asks again for this room. From scratch: Windows ignores a request it believes it already has. On the main thread.
pub(super) fn reserve_again(app: &AppHandle, lost: Vec<String>) {
    desktop::note();
    for label in lost {
        app.state::<Docks>().get().reserved.remove(&label);
        if let Some(owner) = glass::hwnd(&label) { shell::release(owner) }
    }
    apply(app);
}
