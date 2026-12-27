//! One dock and one top bar per screen: where they are, what they show, what the dock clicks do.
use crate::{apps, config::{self, Config, DockCfg, Pin, Place, Position, Theme, LINE}, desktop, i18n, panels::{music::Track, status::{self, Status}}, settings, shell::{self, overlay, taskbar}, update::Update, warn};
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

pub mod actions;
pub mod bar;
pub mod glass;
mod item;
pub mod previews;
pub mod refresh;
mod screens;
mod watch;

pub(crate) use {actions::*, item::*, refresh::*, screens::*, watch::*};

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
