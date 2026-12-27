//! One dock and one top bar per screen: where they are, what they show, what the dock clicks do.
use crate::{update::Update, apps, desktop, config::{self, Config, DockCfg, Pin, Place, Position, Theme, LINE}, glass::{self, Pane}, i18n, music::Track, settings, shell, status::{self, Status}, warn, taskbar, overlay};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::{atomic::Ordering, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{ipc::Response, AppHandle, DragDropEvent, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON},
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP},
        WindowsAndMessaging::{GetCursorPos, EDD_GET_DEVICE_INTERFACE_NAME},
    },
};

/// Depth of the icon window: dock, magnification, label and menu.
const BAND: i32 = 340;
/// Height of the top bar window, menus and panels included.
const BAR_BAND: i32 = 760;
/// Space between the dock and the screen edge, and as much above.
const MARGIN: i32 = 8;
/// Start of the label of the windows laid on the desktop.
const WIDGETS: &str = "widgets-";
pub const TRASH: &str = "shell:RecycleBinFolder";
pub const EXPLORER: &str = r"C:\Windows\explorer.exe";

type Rect = (i32, i32, i32, i32);

/// The title bar of an application the top bar moves into, in logical pixels: its height, then what it keeps
/// for itself: from the left edge, on each side of the middle, and from the right edge.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Fit { height: u32, left: u32, middle: u32, right: u32 }

// ponytail: measured by hand on screenshots at 100 %; read the real buttons (UI Automation) if updates move them.
fn title_bar(exe: &str) -> Option<Fit> {
    let (height, left, middle, right) = match exe.rsplit('\\').next()?.to_ascii_lowercase().as_str() {
        "discord.exe" => (32, 75, 200, 235),
        "spotify.exe" => (64, 215, 275, 290),
        "systemsettings.exe" => (48, 125, 270, 150),
        _ => return None,
    };
    Some(Fit { height, left, middle, right })
}

#[derive(Clone, PartialEq)]
pub struct Screen { pub id: String, device: String, pub label: String, pub bar: String, pub rect: Rect, pub scale: f64 }

impl Screen {
    /// "Screen 1", with the number Windows gives it.
    pub fn name(&self) -> String { format!("{} {}", i18n::t("Screen"), self.device.trim_start_matches(|c: char| !c.is_ascii_digit())) }
}

#[derive(Clone, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// app, file, folder, trash, icy, or a name of `config::ELEMENTS`
    pub kind: &'static str,
    pub count: usize,
    active: bool,
    pub pinned: bool,
    /// The dock goes away while this application is maximised.
    hides: bool,
    /// The number on its dot, when Windows gives it.
    badge: usize,
    /// Something not read, with or without a number.
    dot: bool,
    /// The badge the application drew on its taskbar button, by its number; 0 without one.
    drawn: u32,
    /// The line of the dock is just before this one.
    split: bool,
    /// Right-hand part: File Explorer, your folders and the Recycle Bin.
    right: bool,
    #[serde(skip)]
    pub launch: String,
    #[serde(skip)]
    pub windows: Vec<isize>,
    /// Its windows on the other screens, when this dock counts none: a click shows them.
    elsewhere: Vec<isize>,
}

impl Item {
    /// What stands on the right of the dock: always there, never counted.
    pub fn place(key: &str, name: String, kind: &'static str) -> Self {
        Self { key: key.into(), name, kind, count: 0, active: false, pinned: true, hides: false, badge: 0, dot: false, drawn: 0, split: false, right: true, launch: key.into(), windows: vec![], elsewhere: vec![] }
    }
}

impl From<&Pin> for Item {
    fn from(p: &Pin) -> Self {
        Self { key: p.exe.clone(), name: p.name.clone(), kind: "app", count: 0, active: false, pinned: true, hides: false, badge: 0, dot: false, drawn: 0, split: false, right: false, launch: p.launch.clone(), windows: vec![], elsewhere: vec![] }
    }
}

#[derive(Default)]
pub struct State {
    pub cfg: Config,
    pub screens: Vec<Screen>,
    pub items: HashMap<String, Vec<Item>>,
    /// Last content sent to each page: only changes are sent.
    pub sent: HashMap<String, String>,
    /// Clickable zones of each dock and bar, in screen coordinates.
    hit: HashMap<String, Vec<Rect>>,
    /// Screen edge that brings each hidden dock back, and docks that are back right now.
    edges: HashMap<String, Rect>,
    out: HashSet<String>,
    /// Where each dock window must be, and the space already reserved for it.
    spots: HashMap<String, (isize, i32, i32)>,
    reserved: HashMap<String, (u32, Rect)>,
    /// Docks hidden behind a full screen application.
    pub full: HashSet<String>,
    /// Docks hidden under a maximised application, as chosen on its icon. They keep no room meanwhile.
    pub under: HashSet<String>,
    /// Bars that sit in the title bar of the maximised application of their screen.
    fused: HashMap<String, Fit>,
    /// Bars with an open panel: visible even without a bar.
    panels: HashSet<String>,
    /// Bars whose window covers the screen, for a panel opened from the dock or the desktop.
    stretched: HashSet<String>,
    /// Screen called over a full screen application: its dock and bar show until the panel closes.
    pub over: Option<(String, Instant)>,
    pub names: HashMap<String, String>,
    /// The folder each File Explorer window shows, and where the folders of the docks really are.
    shown: HashMap<isize, String>,
    places: HashMap<String, String>,
    /// Some File Explorer window is open, as the last look at the windows found it.
    explorer_open: bool,
    /// Front-most window of each screen, by bar.
    front: HashMap<String, isize>,
    status: Status,
    /// Settings window: screens whose dock is being set up, and applications it offers.
    pub edited: Vec<String>,
    pub known: Vec<Pin>,
    pub update: Update,
}

impl State {
    /// Lets a page ask for the icon of these items and open them.
    pub fn offer(&mut self, label: &str, new: impl Iterator<Item = Item>) {
        let list = self.items.entry(label.into()).or_default();
        for i in new { if !list.iter().any(|o| o.key == i.key) { list.push(i) } }
    }

    /// The File Explorer windows that show this folder.
    fn open_on(&self, folder: &str) -> Vec<isize> { showing(&self.shown, &self.places, folder) }

    /// A full screen application covers every screen and no panel is called over it: nothing of ours shows,
    /// so there is nothing to keep up to date. A game gets the processor to itself.
    fn unseen(&self) -> bool { self.over.is_none() && !self.screens.is_empty() && self.screens.iter().all(|x| self.full.contains(&x.label)) }

    /// What the pages of at least one screen show, and is worth reading again and again.
    fn needs(&self) -> status::Needs {
        let any = |f: fn(&DockCfg) -> bool| self.screens.iter().any(|x| f(self.cfg.dock(&x.id)));
        status::Needs { badges: any(|d| d.badges), notices: any(|d| d.date != Place::Hidden), music: any(|d| d.music != Place::Hidden) }
    }

    /// Where the docks are on screen: left, top, width, height.
    pub fn dock_zones(&self) -> Vec<Rect> {
        self.screens.iter().filter(|x| self.cfg.dock(&x.id).dock).filter_map(|x| self.hit.get(&x.label)).flatten().copied().collect()
    }
}

pub struct Docks(Mutex<State>);

impl Docks {
    pub fn load() -> Self { Self(Mutex::new(State { cfg: config::load(), ..Default::default() })) }
    pub fn get(&self) -> MutexGuard<'_, State> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
}

/// Hardware id of the screen: it does not change when Windows renumbers.
fn hardware_id(device: &str) -> String {
    let mut d: DISPLAY_DEVICEW = unsafe { mem::zeroed() };
    d.cb = mem::size_of::<DISPLAY_DEVICEW>() as u32;
    unsafe { EnumDisplayDevicesW(shell::wide(device).as_ptr(), 0, &mut d, EDD_GET_DEVICE_INTERFACE_NAME) };
    let id = String::from_utf16_lossy(&d.DeviceID[..d.DeviceID.iter().position(|&c| c == 0).unwrap_or(0)]);
    if id.is_empty() { device.into() } else { id }
}

fn screens(app: &AppHandle) -> Vec<Screen> {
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
struct Surface<'a> { label: &'a str, page: &'a str, window: Rect, reserve: Option<(u32, Rect)> }

fn place_bar(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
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
fn bar_window(st: &State, s: &Screen) -> Rect {
    let cfg = st.cfg.dock(&s.id);
    let ((x, y, w, h), band) = (s.rect, ((BAR_BAND as f64 * s.scale).round() as i32).min(s.rect.3));
    // One pixel short: Windows would take it for a full screen application.
    if st.stretched.contains(&s.bar) { (x, y, w, h - 1) } else if cfg.low() && !cfg.up() { (x, y + h - band, w, band) } else { (x, y, w, band) }
}

/// Moves the window of a bar after `stretched` changed. On the main thread.
fn resize_bar(app: &AppHandle, bar: &str) {
    let docks = app.state::<Docks>();
    let Some(win) = app.get_webview_window(bar) else { return };
    let rect = { let mut st = docks.get(); let Some(s) = st.screens.iter().find(|x| x.bar == bar) else { return };
        let r = bar_window(&st, s); if let Some(spot) = st.spots.get_mut(bar) { (spot.1, spot.2) = (r.0, r.1) } r };
    let _ = win.set_position(PhysicalPosition::new(rect.0, rect.1));
    let _ = win.set_size(PhysicalSize::new(rect.2 as u32, rect.3 as u32));
}

fn place_dock(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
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
fn place_widgets(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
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
            .title("").decorations(false).transparent(true).no_redirection_bitmap(true).shadow(false)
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

fn settle(app: &AppHandle, s: Surface) -> tauri::Result<()> {
    let win = match app.get_webview_window(s.label) {
        Some(w) => w,
        None => {
            let w = WebviewWindowBuilder::new(app, s.label, WebviewUrl::App(s.page.into()))
                // Without a title, screenshot tools do not offer this mostly invisible window.
                .title("").decorations(false).transparent(true).no_redirection_bitmap(true).shadow(false)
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
fn show(app: &AppHandle) {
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

fn showing(shown: &HashMap<isize, String>, places: &HashMap<String, String>, folder: &str) -> Vec<isize> {
    let Some(place) = places.get(folder) else { return vec![] };
    shown.iter().filter(|(_, p)| p.eq_ignore_ascii_case(place)).map(|(h, _)| *h).collect()
}

/// Asks Explorer what its windows show.
fn read_folders(app: &AppHandle) {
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

fn items(cfg: &Config, screen: &Screen, wins: &[apps::Win], front: isize, track: Option<&Track>, names: &mut HashMap<String, String>, folder: impl Fn(&str) -> Vec<isize>) -> Vec<Item> {
    let here: Vec<&apps::Win> = wins.iter().filter(|w| cfg.all_windows || w.screen == screen.device).collect();
    let mut used = HashSet::new();
    // File Explorer belongs on the right, with the folders.
    let explorer: Vec<&apps::Win> = here.iter().filter(|w| w.exe.eq_ignore_ascii_case(EXPLORER)).copied().collect();
    used.extend(explorer.iter().map(|w| w.hwnd));
    let pins: Vec<&Pin> = cfg.apps(&screen.id).pins.iter().filter(|p| !p.exe.eq_ignore_ascii_case(EXPLORER)).collect();
    let owners: Vec<Option<usize>> = here.iter().map(|w| apps::owner(&pins, &w.exe)).collect();
    let mut list: Vec<Item> = pins.iter().enumerate().map(|(n, &p)| {
        let mine: Vec<isize> = here.iter().zip(&owners).filter(|(_, o)| **o == Some(n)).map(|(w, _)| w.hwnd).collect();
        used.extend(mine.iter().copied());
        // Only open on another screen: kept in mind, without counting it here.
        let elsewhere = if mine.is_empty() { wins.iter().filter(|w| apps::owner(&pins, &w.exe) == Some(n)).map(|w| w.hwnd).collect() } else { vec![] };
        Item { count: mine.len(), active: mine.contains(&front), windows: mine, elsewhere, ..p.into() }
    }).collect();
    // Then the applications open but not pinned, in a stable order.
    let mut others: Vec<Item> = vec![];
    for w in here.iter().filter(|w| !used.contains(&w.hwnd)) {
        let key = apps::stable_exe(&w.exe);
        match others.iter_mut().find(|i| i.key == key) {
            Some(i) => { i.count += 1; i.active |= w.hwnd == front; i.windows.push(w.hwnd) }
            None => {
                let name = names.entry(key.clone()).or_insert_with(|| apps::name_of(&key)).clone();
                others.push(Item { key: key.clone(), name, kind: "app", count: 1, active: w.hwnd == front, pinned: false, hides: false, badge: 0, dot: false, drawn: 0, split: false, right: false, launch: key, windows: vec![w.hwnd], elsewhere: vec![] });
            }
        }
    }
    others.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.key.cmp(&b.key)));
    list.append(&mut others);
    let (apps_end, own) = (list.len(), cfg.dock(&screen.id));
    // The search and the music start the right-hand part, the other elements of the bar end it.
    let music = track.filter(|_| own.music == Place::Dock).map(|t| {
        let name = if t.artist.is_empty() { t.title.clone() } else { format!("{}, {}", t.title, t.artist) };
        Item { active: t.playing, ..Item::place("music", name, "music") }
    });
    let search = (own.search == Place::Dock).then(|| Item::place("search", i18n::t("Search"), "search"));
    list.extend(if own.search_first() { [search, music] } else { [music, search] }.into_iter().flatten());
    // A folder of the dock keeps its own windows, File Explorer has the other ones.
    let kept = cfg.apps(&screen.id);
    let place = |key: &str, name: String, kind| {
        let mine = folder(key);
        let windows: Vec<isize> = explorer.iter().map(|w| w.hwnd).filter(|h| mine.contains(h)).collect();
        Item { count: windows.len(), active: windows.contains(&front), windows, ..Item::place(key, name, kind) }
    };
    let mut right: Vec<Item> = vec![];
    for d in &kept.folders {
        let name = names.entry(d.clone()).or_insert_with(|| apps::folder_name(d)).clone();
        right.push(place(d, name, "folder"));
    }
    if kept.trash { right.push(place(TRASH, i18n::t("Recycle Bin"), "trash")) }
    let explorer: Vec<&apps::Win> = explorer.iter().filter(|w| !right.iter().any(|i| i.windows.contains(&w.hwnd))).copied().collect();
    let files = Item {
        count: explorer.len(), active: explorer.iter().any(|w| w.hwnd == front), windows: explorer.iter().map(|w| w.hwnd).collect(),
        elsewhere: if explorer.is_empty() { wins.iter().filter(|w| w.exe.eq_ignore_ascii_case(EXPLORER) && w.screen != screen.device).map(|w| w.hwnd).collect() } else { vec![] },
        ..Item::place(EXPLORER, i18n::t("File Explorer"), "app")
    };
    // Not kept, it is an open application like any other.
    if kept.explorer { list.push(files) } else if files.count > 0 { list.insert(apps_end, Item { pinned: false, right: false, ..files }) }
    list.append(&mut right);
    list.extend(elements(own));
    // Without the top bar, Icy lives in the dock: the settings must stay within reach.
    if !own.bar || own.icy == Place::Dock { list.insert(0, Item { right: false, ..Item::place("icy", "Icynook".into(), "icy") }) }
    for i in list.iter_mut().filter(|i| i.kind == "app") { i.hides = own.hide_over.contains(&i.key) }
    placed(list, &own.arrangement)
}

/// The network, the sound and the others, when the dock is their place.
fn elements(own: &DockCfg) -> Vec<Item> {
    let chosen = config::ELEMENTS.into_iter().filter(|k| match *k {
        "net" => own.net == Place::Dock,
        "display" => own.display == Place::Dock,
        "sound" => own.sound == Place::Dock,
        "date" => own.date == Place::Dock,
        "background" => own.background == Place::Dock,
        _ => false,
    });
    let mut list: Vec<&'static str> = chosen.collect();
    list.sort_by_key(|k| own.order.split(' ').position(|o| o == *k));
    list.into_iter().map(|k| {
        let name = match k { "net" => "Network", "display" => "Brightness", "sound" => "Sound", "date" => "Notifications and calendar", _ => "Running in the background" };
        Item::place(k, i18n::t(name), k)
    }).collect()
}

/// The icons in the order chosen by dragging them, and the line where it was left. New ones: an application
/// comes before the line, the rest at the end, Icy at the start.
fn placed(mut list: Vec<Item>, order: &[String]) -> Vec<Item> {
    let default = list.iter().position(|i| i.right);
    let line = if order.is_empty() { default } else {
        let at = |k: &str| order.iter().position(|o| o == k);
        let (edge, mut before) = (at(LINE), 0);
        let mut ranked: Vec<(usize, usize, Item)> = list.drain(..).enumerate().map(|(n, i)| {
            let rank = match at(&i.key) {
                Some(r) => 2 * r + 2,
                None if i.kind == "icy" => 0,
                None if i.kind == "app" && !i.right => edge.map_or(usize::MAX - 1, |e| 2 * e + 1),
                None => usize::MAX,
            };
            (rank, n, i)
        }).collect();
        ranked.sort_by_key(|r| (r.0, r.1));
        if let Some(e) = edge { before = ranked.iter().filter(|r| r.0 < 2 * e + 2).count() }
        list.extend(ranked.into_iter().map(|r| r.2));
        edge.map_or(default, |_| Some(before))
    };
    // A line at an end of the dock separates nothing.
    if let Some(i) = line.filter(|n| *n > 0).and_then(|n| list.get_mut(n)) { i.split = true }
    list
}

/// The dot of an icon is the one Windows would show on its taskbar button, on the screen where the application is
/// open. From the application itself when it told us; otherwise from what the hidden taskbar says.
fn badge(list: &mut [Item], on: bool, marks: &[taskbar::Mark]) {
    for i in list.iter_mut().filter(|i| on && i.kind == "app" && i.count > 0) {
        if let Some(drawn) = overlay::number(&i.windows) {
            (i.drawn, i.dot) = (drawn, drawn != 0);
            continue
        }
        let theirs: Vec<usize> = marks.iter().filter(|m| m.of(&i.key, &i.name)).map(|m| m.count).collect();
        // A badge the application drew itself has a number Windows does not tell ("Unread messages").
        i.badge = if theirs.contains(&0) { 0 } else { theirs.iter().copied().max().unwrap_or(0) };
        i.dot = !theirs.is_empty();
    }
}

/// What every page knows about the looks.
pub fn look(c: &Config) -> serde_json::Value {
    let mut icy = serde_json::json!(c.icy);
    icy["weather"] = crate::weather::now().map_or("", |n| n.sky).into();
    serde_json::json!({ "theme": c.theme, "material": c.material, "accent": c.accent, "symbols": c.symbols, "motion": c.motion, "language": i18n::choose(c.language), "icy": icy, "emergency": shell::EMERGENCY.get().unwrap_or(&'M') })
}

/// The front-most window of a screen covers it: the dock goes away, even when clicking on the other screen.
/// Also for every screen covered by the window in front, listed in the taskbar or not.
/// Before everything else, which may be slow while a game starts.
fn hide_behind_full(app: &AppHandle, wins: &[apps::Win], front: isize) {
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
fn name_new(app: &AppHandle, wins: &[apps::Win]) {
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
        ("icy", _) => return crate::bar::bar_action(app, win, if action == "open" { "settings".into() } else { action }),
        ("search", _) => { crate::launcher::open(&app, "search"); }
        ("music", "open") => { tauri::async_runtime::spawn(crate::music::music_action("toggle".into(), None)); }
        ("music", "next" | "previous") => { tauri::async_runtime::spawn(crate::music::music_action(action, None)); }
        ("app" | "folder" | "trash", "open") if !i.windows.is_empty() => {
            // Like the Windows taskbar: bring to front, minimise, or go to the next one if there are several.
            if !i.windows.contains(&apps::foreground()) { apps::focus(i.windows[0]) }
            else if i.windows.len() == 1 { apps::minimize(i.windows[0]) }
            else { apps::focus(*i.windows.last().unwrap()) }
        }
        // Its own menu, with what it offers. Unknown to us: the icons of Windows, where it is a right click away.
        ("app", "menu") => { apps::focus(near); if !crate::tray::menu(&i.key) { peek(&app) } }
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

/// The application is in front again, and the panel did not notice: a safety net.
fn back_to_full(app: &AppHandle, wins: &[apps::Win], front: isize) {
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

/// Does the work area still leave out this reserved band? Both are left, top, right, bottom.
fn room_kept(edge: u32, band: Rect, work: Rect) -> bool {
    match edge { ABE_LEFT => work.0 >= band.2, ABE_TOP => work.1 >= band.3, ABE_RIGHT => work.2 <= band.0, _ => work.3 <= band.1 }
}

/// Windows can drop the room of a dock or a bar while running, and maximised windows then go under it.
fn room_lost(st: &State) -> Vec<String> {
    st.reserved.iter().filter(|(_, &(edge, band))| shell::work_area(band).is_some_and(|work| !room_kept(edge, band, work))).map(|(l, _)| l.clone()).collect()
}

/// Asks again for this room. From scratch: Windows ignores a request it believes it already has. On the main thread.
fn reserve_again(app: &AppHandle, lost: Vec<String>) {
    desktop::note();
    for label in lost {
        app.state::<Docks>().get().reserved.remove(&label);
        if let Some(owner) = glass::hwnd(&label) { shell::release(owner) }
    }
    apply(app);
}

/// Follows the open windows, the screens and the taskbars Explorer might bring back.
// ponytail: polls every 300 ms; event hooks if the delay or the cost matters
pub fn watch_windows(app: AppHandle) {
    apps::com();
    let (mut peeked, mut off) = (false, 15);
    let (mut checked, mut suspect) = (Instant::now(), vec![]);
    // Apart: sound or network may answer slowly, and the dock must not wait.
    let h = app.clone();
    std::thread::spawn(move || {
        apps::com();
        loop {
            let needs = { let d = h.state::<Docks>(); let s = d.get(); (shell::is_active() && !s.unseen()).then(|| s.needs()) };
            if let Some(needs) = needs { let now = status::read(needs); h.state::<Docks>().get().status = now }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
    let h = app.clone();
    std::thread::spawn(move || {
        apps::com_apart();
        loop {
            if shell::is_active() && !h.state::<Docks>().get().unseen() { read_folders(&h) }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut again = glass::SCREENS_CHANGED.swap(false, Ordering::Relaxed);
        if shell::is_active() {
            let docks = app.state::<Docks>();
            // End of the Windows taskbar preview: the dock takes its place back.
            let peek = shell::peeking().is_some();
            if peeked && !peek { let h = app.clone(); let _ = app.run_on_main_thread(move || show(&h)); }
            peeked = peek;
            // Taskbars are back: Explorer may have restarted and forgotten the reserved space.
            if shell::rehide() { docks.get().reserved.clear(); again = true }
            // Windows shifts windows when the work area changes: put the dock back in place.
            again |= docks.get().spots.values().any(|&(h, x, y)| apps::corner(h).is_some_and(|c| c != (x, y)));
            // Missing twice, two seconds apart: not just Windows still busy with a new request.
            if checked.elapsed() >= Duration::from_secs(2) {
                checked = Instant::now();
                let now = room_lost(&docks.get());
                let lost: Vec<String> = now.iter().filter(|l| suspect.contains(*l)).cloned().collect();
                suspect = now;
                if !lost.is_empty() {
                    suspect.clear();
                    let h = app.clone();
                    let _ = app.run_on_main_thread(move || reserve_again(&h, lost));
                }
            }
        }
        if again {
            let h = app.clone();
            let _ = app.run_on_main_thread(move || apply(&h));
        }
        // The five seconds after going back to Windows.
        if !shell::is_active() { if off < 15 { off += 1; shell::reshow() } continue }
        off = 0;
        refresh(&app);
    }
}

/// Outside the dock, the transparent window lets clicks through. Also watches for the mouse nearing
/// the edge of a hidden dock, without intercepting anything.
// ponytail: polls, fast only while the mouse moves; a global hook would add its delay to every input, games included
pub fn watch_mouse(app: AppHandle) {
    let (mut over, mut close): (HashMap<String, bool>, HashMap<String, bool>) = Default::default();
    let (mut last, mut moved_at, mut unseen) = ((0, 0, false), Instant::now(), false);
    let mut drag = desktop::Drag::default();
    loop {
        // A still mouse is looked at less often: its first move is seen 50 ms late at worst.
        let wait = if !shell::is_active() || unseen { 100 } else if moved_at.elapsed() < Duration::from_secs(1) { 15 } else { 50 };
        std::thread::sleep(Duration::from_millis(wait));
        if !shell::is_active() { continue }
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } == 0 { continue }
        // A slider or an icon being dragged keeps the mouse, even outside.
        let held = unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0;
        if (p.x, p.y, held) != last { (last, moved_at) = ((p.x, p.y, held), Instant::now()) }
        drag.follow(p.x, p.y, held);
        let within = |r: &Rect| p.x >= r.0 && p.x < r.0 + r.2 && p.y >= r.1 && p.y < r.1 + r.3;
        let now: Vec<(String, bool, Option<bool>)> = {
            let docks = app.state::<Docks>();
            let s = docks.get();
            unseen = s.unseen();
            s.hit.iter().map(|(k, zones)| {
                let inside = zones.iter().any(within);
                // The dock and the groups beside it come and go together.
                let both = || s.screens.iter().filter(|x| x.label == *k || x.bar == *k).flat_map(|x| [&x.label, &x.bar]).filter_map(|l| s.hit.get(l)).flatten().any(within);
                (k.clone(), inside, s.edges.get(k).map(|e| within(e) || both()))
            }).collect()
        };
        for (label, inside, near) in now {
            let inside = inside || held && over.get(&label) == Some(&true);
            let (moved, came) = (over.insert(label.clone(), inside) != Some(inside), near.is_some() && close.insert(label.clone(), near == Some(true)) != near);
            if !moved && !came { continue }
            let Some(win) = app.get_webview_window(&label) else { continue };
            if came { let _ = win.eval(format!("window.reach && reach({})", near == Some(true))); }
            if moved {
                let _ = win.set_ignore_cursor_events(!inside);
                if !inside { let _ = win.eval("window.leave && leave()"); }
            }
        }
    }
}

pub fn check_rules() {
    assert_eq!(title_bar(r"C:\Users\a\AppData\Local\Discord\app-1\Discord.exe").map(|f| f.height), Some(32));
    assert!(title_bar(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe").is_some() && title_bar(r"C:\Windows\explorer.exe").is_none());
    let app = |k: &str| Item { kind: "app", right: false, ..Item::place(k, k.into(), "app") };
    let list = || vec![app("a"), app("b"), app("new"), Item::place("down", "down".into(), "folder"), Item::place("sound", "sound".into(), "sound")];
    let shown = |order: &str| placed(list(), &order.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).iter()
        .map(|i| if i.split { format!("|{}", i.key) } else { i.key.clone() }).collect::<Vec<_>>().join(" ");
    assert_eq!(shown(""), "a b new |down sound");
    // Anything goes anywhere, the line too. An application that was never dragged stays before the line.
    assert_eq!(shown("sound b | down a"), "sound b new |down a");
    assert_eq!(shown("| down a b"), "new |down a b sound");
    assert_eq!(shown("b a"), "b a new |down sound");
    // Pinned and open on the other screen only: nothing counted here, but a click knows where to go.
    let exe = r"C:\P\Chat\chat.exe";
    let mut cfg = Config::default();
    cfg.apps_mut("one").pins = vec![Pin { name: "Chat".into(), launch: exe.into(), exe: exe.into() }];
    let screen = Screen { id: "one".into(), device: "1".into(), label: "dock-one".into(), bar: "bar-one".into(), rect: (0, 0, 1920, 1080), scale: 1.0 };
    let win = |hwnd, at: &str| apps::Win { hwnd, exe: exe.into(), screen: at.into(), full: false, minimized: false };
    let chat = |wins: &[apps::Win]| items(&cfg, &screen, wins, 0, None, &mut HashMap::new(), |_| vec![]).into_iter().find(|i| i.key == exe).map(|i| (i.count, i.elsewhere));
    assert_eq!(chat(&[win(7, "2")]), Some((0, vec![7])));
    assert_eq!(chat(&[win(7, "2"), win(8, "1")]), Some((1, vec![])));
    // The choice made on an icon marks it, on its own dock only.
    cfg.dock_mut("one").hide_over = vec![exe.into()];
    let hides = |id: &str| { let at = Screen { id: id.into(), ..screen.clone() }; items(&cfg, &at, &[win(9, "1")], 0, None, &mut HashMap::new(), |_| vec![]).iter().any(|i| i.hides) };
    assert!(hides("one") && !hides("two"));
    // The dot: a plain one for a badge the application drew, and only on the screen where it is open.
    let marks = |help| [help, "2 notifications"].into_iter().filter_map(|h| taskbar::Mark::new("chat", "Chat", h)).collect::<Vec<_>>();
    let dot = |wins: &[apps::Win], help| {
        let mut list = items(&cfg, &screen, wins, 0, None, &mut HashMap::new(), |_| vec![]);
        badge(&mut list, true, &marks(help));
        list.into_iter().find(|i| i.key == exe).map(|i| (i.dot, i.badge))
    };
    assert_eq!(dot(&[win(8, "1")], "Unread messages"), Some((true, 0)));
    assert_eq!(dot(&[win(8, "1")], "0 notifications"), Some((true, 2)));
    assert_eq!(dot(&[win(7, "2")], "Unread messages"), Some((false, 0)));
    assert_eq!(dot(&[], "Unread messages"), Some((false, 0)));
    // A dock at the bottom keeps its room only while the work area stops above it.
    let band = (0, 996, 1920, 1080);
    assert!(room_kept(ABE_BOTTOM, band, (0, 0, 1920, 996)));
    assert!(!room_kept(ABE_BOTTOM, band, (0, 0, 1920, 1080)));
}
