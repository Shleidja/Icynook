//! Settings: each screen has its own. A change goes to one of them, or to all.
use crate::{apps, shell};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, fs, io, path::PathBuf};

/// A pinned application. `exe` identifies its windows, `launch` opens it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin { pub name: String, pub launch: String, pub exe: String }

/// Lowercase enums, as the pages and the settings file spell them.
macro_rules! choices {
    ($($(#[$doc:meta])* $name:ident { $($value:ident),+ })+) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "lowercase")]
        pub enum $name { $($value),+ }
    )+};
}

choices! {
    Position { Left, Top, Bottom, Right }
    /// Along its edge: from the left or the top, in the middle, or from the right or the bottom.
    Align { Start, Center, End }
    Shape { Soft, Round, Square }
    Theme { Light, Dark }
    /// What shows behind the dock and the bar.
    Material { Glass, Clear, Solid }
    /// Behind the icons that do not fill their shape.
    Tile { White, Dark, Accent, None }
    /// Hovering an icon shows the windows of its application: from the first one, from two, or never.
    Previews { Always, Several, Never }
    /// The drawn symbols of the dock and of the bar: like the text around them, or always the same.
    Symbols { Auto, White, Dark, Accent }
    Motion { Smooth, Fast, None }
    Language { Auto, En, Fr }
    /// Install updates on request, unattended, or never look for them.
    Updates { Ask, Auto, Never }
}

/// Where an element is. On the desktop: only the search and the music. Icy is never hidden.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place { Left, Center, #[serde(alias = "bar")] Right, Dock, Desktop, Hidden }

/// Where the bar is. Everywhere but at the top, it becomes two groups as high as the dock: at both ends
/// of the bottom edge, close to the dock, or in one piece with it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge { Top, Bottom, Near, One }

/// Held with the space bar, it opens the search.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchKey { Alt, Ctrl, None }

/// What has a place of its own in the bar, in the usual order.
pub const ELEMENTS: [&str; 7] = ["search", "music", "background", "net", "display", "sound", "date"];

/// In `arrangement`, the line of the dock between two groups of icons.
pub const LINE: &str = "|";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockCfg {
    pub dock: bool,
    /// In pixels: icons, space between them, padding around them, corner radius of the dock.
    pub size: u32,
    pub gap: u32,
    pub padding: u32,
    pub radius: u32,
    /// Magnification of the hovered icon, and how many neighbours follow it on each side.
    pub zoom: u32,
    pub neighbours: u32,
    /// Opacity of the glass.
    pub opacity: u32,
    pub position: Position,
    pub align: Align,
    /// Over a maximised window, the glass goes from edge to edge and touches it: no strip of wallpaper around the dock.
    pub flush: bool,
    pub shape: Shape,
    pub tile: Tile,
    pub previews: Previews,
    /// A dot on the icons of the applications with a notification.
    pub badges: bool,
    pub pins: Vec<Pin>,
    pub folders: Vec<String>,
    /// On both sides of the folders. Without its icon, File Explorer still shows while a window of it is open.
    pub explorer: bool,
    pub trash: bool,
    /// Top bar: name of the active application, floating islands or full bar, sizes.
    pub bar: bool,
    pub app_name: bool,
    /// Prototype: over a maximised Discord, Spotify or Windows Settings, the top bar moves into their title bar.
    pub fuse: bool,
    pub floating: bool,
    pub bar_height: u32,
    pub bar_font: u32,
    pub bar_icons: u32,
    pub edge: Edge,
    /// Left or right in the bar, or in the dock. Without a bar it is always in the dock.
    pub icy: Place,
    pub music: Place,
    /// Title and artist next to its symbol, in the bar.
    pub music_text: bool,
    /// The cover of the track rather than a note.
    pub cover: bool,
    pub search: Place,
    /// A field with its name rather than a magnifying glass, in the bar.
    pub search_field: bool,
    /// The date under the time.
    pub date_full: bool,
    pub net: Place,
    pub display: Place,
    pub sound: Place,
    pub date: Place,
    /// The button of the applications running in the background.
    pub background: Place,
    /// Names of `ELEMENTS`, in the order chosen inside a group. Empty: the usual one.
    pub order: String,
    /// The icons of the dock as they were last dragged: their keys, and `LINE`. Empty: the usual order.
    pub arrangement: Vec<String>,
    /// Applications under which this dock goes away while their window is maximised: their keys.
    pub hide_over: Vec<String>,
    /// The dock slides away and windows take its place. It comes back when the mouse is `reach` pixels
    /// from the edge, and leaves `hide_delay` milliseconds after it.
    pub auto_hide: bool,
    pub hide_delay: u32,
    pub reach: u32,
    /// When back, it covers the windows. Otherwise they make room for it.
    pub overlay: bool,
}

impl Default for DockCfg {
    fn default() -> Self {
        Self {
            dock: true, size: 52, gap: 8, padding: 8, radius: 20, zoom: 125, neighbours: 1, opacity: 45, position: Position::Bottom, align: Align::Center, flush: true, shape: Shape::Soft, tile: Tile::White, previews: Previews::Several, badges: true,
            pins: vec![], folders: vec!["shell:Downloads".into()], explorer: true, trash: true, bar: true, app_name: true, fuse: false, floating: true, bar_height: 36, bar_font: 13, bar_icons: 16, edge: Edge::One,
            icy: Place::Left, music: Place::Right, music_text: true, cover: true, search: Place::Left, search_field: false, date_full: true, net: Place::Right, display: Place::Right, sound: Place::Right, date: Place::Right, background: Place::Right, order: String::new(), arrangement: vec![], hide_over: vec![],
            auto_hide: false, hide_delay: 500, reach: 20, overlay: true,
        }
    }
}

impl DockCfg {
    /// A hand-edited file must not produce an unusable dock.
    pub fn sanitize(&mut self) {
        for (v, min, max) in [
            (&mut self.size, 24, 96), (&mut self.gap, 0, 32), (&mut self.padding, 0, 32), (&mut self.radius, 0, 64), (&mut self.zoom, 100, 200),
            (&mut self.neighbours, 0, 3), (&mut self.opacity, 10, 90), (&mut self.bar_height, 24, 56), (&mut self.bar_font, 10, 20), (&mut self.bar_icons, 12, 28),
            (&mut self.hide_delay, 0, 5000), (&mut self.reach, 2, 200),
        ] { *v = (*v).clamp(min, max) }
        self.folders.truncate(12);
        self.arrangement.truncate(KEPT);
        // On a side of the screen, the dock only sits in the middle of it.
        if matches!(self.position, Position::Left | Position::Right) { self.align = Align::Center }
        if !self.order.is_empty() {
            let mut list: Vec<&str> = vec![];
            for k in self.order.split_whitespace().chain(ELEMENTS) { if ELEMENTS.contains(&k) && !list.contains(&k) { list.push(k) } }
            self.order = list.join(" ");
        }
    }

    /// Takes an element off this screen, from its menu. Icy is never hidden.
    pub fn hide(&mut self, element: &str) {
        let place = match element {
            "search" => &mut self.search, "music" => &mut self.music, "background" => &mut self.background, "net" => &mut self.net,
            "display" => &mut self.display, "sound" => &mut self.sound, "date" => &mut self.date, _ => return,
        };
        *place = Place::Hidden;
    }

    /// In the dock, the music comes first unless an order was chosen.
    pub fn search_first(&self) -> bool { self.order.find("search").zip(self.order.find("music")).is_some_and(|(s, m)| s < m) }

    /// The bar is made of two groups as high as the dock, along the bottom edge or beside the dock.
    pub fn low(&self) -> bool { self.bar && self.edge != Edge::Top }

    /// The top bar may share the title bar of an application. A dock at the top would cover it.
    pub fn fuses(&self) -> bool { self.fuse && self.bar && !self.low() && !(self.dock && self.position == Position::Top) }

    /// One pane of glass for the dock and both groups. The bar draws it.
    pub fn one(&self) -> bool { self.together() && self.edge == Edge::One }

    /// The dock and the groups beside it share the bottom edge, or the top one.
    pub fn together(&self) -> bool { self.low() && self.dock && matches!(self.position, Position::Bottom | Position::Top) }

    /// Both are at the top.
    pub fn up(&self) -> bool { self.together() && self.position == Position::Top }

    /// Height the bar reserves at the top of the screen, margin of the floating islands included.
    pub fn bar_band(&self) -> u32 { self.bar_height + if self.floating { 12 } else { 0 } }
}

const KEPT: usize = 200;

/// The new order of a dock. What is not on screen right now, a player that is closed for example, keeps its neighbour.
pub fn arranged(old: &[String], new: Vec<String>) -> Vec<String> {
    let mut all = new;
    for (n, k) in old.iter().enumerate() {
        if all.contains(k) { continue }
        let at = old[..n].iter().rev().find_map(|p| all.iter().position(|x| x == p)).map_or(0, |i| i + 1);
        all.insert(at, k.clone());
    }
    all.truncate(KEPT);
    all
}

/// Icy, the snowflake. `auto`: the costume follows the date, the mood follows the time of day.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Icy {
    pub costume: String,
    pub mood: String,
    /// One of `COLOURS` in icy.js. Anything else is the usual blue.
    pub colour: String,
    /// `all`, `seasons` or `none`.
    pub events: String,
    /// YYYY-MM-DD, or empty. Never leaves this computer.
    pub birthday: String,
    /// For the weather. Empty: no weather, and nothing is asked on the Internet.
    pub city: String,
    /// Its two letters, for the flag. Empty when unknown.
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Default for Icy {
    fn default() -> Self { Self { costume: "auto".into(), mood: "auto".into(), colour: "blue".into(), events: "all".into(), birthday: String::new(), city: String::new(), country: String::new(), latitude: 0.0, longitude: 0.0 } }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Every dock keeps the applications and folders of `shared`, instead of its own.
    pub same_apps: bool,
    /// Each dock shows the windows of every screen, not only its own.
    pub all_windows: bool,
    /// For a screen never seen before: what was last chosen for all of them.
    pub shared: DockCfg,
    /// By hardware id: Windows may swap screens 1 and 2.
    pub screens: BTreeMap<String, DockCfg>,
    pub theme: Theme,
    pub material: Material,
    /// Accent colour, #rrggbb.
    pub accent: String,
    pub symbols: Symbols,
    pub motion: Motion,
    pub language: Language,
    pub icy: Icy,
    pub desktop_icons: bool,
    pub search_key: SearchKey,
    /// The Windows key opens our start menu instead of the one of Windows.
    pub windows_key: bool,
    /// The letter of the emergency shortcut, with Ctrl+Alt+Shift. One of `EMERGENCY`.
    pub emergency_key: char,
    /// Applications at the front of the start menu. Those of the dock until the first change.
    pub start: Option<Vec<Pin>>,
    /// The start menu opens on every application rather than on these.
    pub start_all: bool,
    pub updates: Updates,
    /// Start with Windows is wanted: put it back if a reinstall removed it.
    pub startup: bool,
    /// The welcome was shown. Settings from before it exist without this: they need none.
    pub welcomed: bool,
    /// Last version whose release notes were shown.
    pub seen_version: String,
    /// The one before it: the notes shown after an update start from there.
    pub came_from: String,
    /// Settings kept under a name: those of a dock, then the looks.
    pub presets: BTreeMap<String, Preset>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset { pub dock: Map<String, Value>, pub look: Map<String, Value> }

/// Letters offered for the emergency shortcut.
pub const EMERGENCY: [char; 4] = ['M', 'K', 'B', 'Y'];
const ACCENT: &str = "#2f62b5";

impl Default for Config {
    fn default() -> Self {
        Self {
            same_apps: false, all_windows: false, shared: DockCfg::default(), screens: BTreeMap::new(), theme: Theme::Light, material: Material::Glass,
            accent: ACCENT.into(), symbols: Symbols::Auto, motion: Motion::Smooth, language: Language::Auto, icy: Icy::default(), desktop_icons: true, search_key: SearchKey::Alt, windows_key: false, emergency_key: 'M', start: None, start_all: false, updates: Updates::Ask, startup: false, welcomed: true, seen_version: String::new(), came_from: String::new(), presets: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn parse(bytes: &[u8]) -> serde_json::Result<Self> {
        let mut raw: Value = serde_json::from_slice(bytes)?;
        if raw.get("commun").is_some() { raw = from_french(raw) }
        keep_top_bar(&mut raw);
        unlink(&mut raw);
        own_button(&mut raw);
        let mut c: Self = serde_json::from_value(raw)?;
        c.sanitize();
        Ok(c)
    }

    pub fn sanitize(&mut self) {
        self.shared.sanitize();
        self.screens.values_mut().for_each(DockCfg::sanitize);
        if !EMERGENCY.contains(&self.emergency_key) { self.emergency_key = 'M' }
        let hex = self.accent.strip_prefix('#').is_some_and(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
        if !hex { self.accent = ACCENT.into() }
    }

    pub fn dock(&self, screen: &str) -> &DockCfg {
        self.screens.get(screen).unwrap_or(&self.shared)
    }

    /// The dock whose applications and folders this screen shows.
    pub fn apps(&self, screen: &str) -> &DockCfg { if self.same_apps { &self.shared } else { self.dock(screen) } }

    pub fn apps_mut(&mut self, screen: &str) -> &mut DockCfg { if self.same_apps { &mut self.shared } else { self.dock_mut(screen) } }

    /// Every dock, those of the screens unplugged for now included.
    pub fn all_mut(&mut self) -> impl Iterator<Item = &mut DockCfg> { self.screens.values_mut().chain(Some(&mut self.shared)) }

    /// The settings to change for this screen. A screen never seen starts from the shared ones.
    pub fn dock_mut(&mut self, screen: &str) -> &mut DockCfg {
        self.keep(screen);
        self.screens.get_mut(screen).unwrap()
    }

    /// Records the current dock of a screen that followed the shared settings without having its own.
    pub fn keep(&mut self, screen: &str) {
        let shared = &self.shared;
        self.screens.entry(screen.into()).or_insert_with(|| shared.clone());
    }

    /// A screen that has just been plugged in, never seen before, starts with the applications and folders of the main one.
    /// True if there is something to save.
    pub fn welcome(&mut self, screen: &str, main: &str) -> bool {
        if self.screens.contains_key(screen) { return false }
        let from = self.dock(main);
        let d = DockCfg { pins: from.pins.clone(), folders: from.folders.clone(), explorer: from.explorer, trash: from.trash, ..self.shared.clone() };
        self.screens.insert(screen.into(), d);
        true
    }

    pub fn save(&self) -> io::Result<()> {
        shell::write_atomic(&path()?, &serde_json::to_vec_pretty(self)?)
    }
}

/// Up to 0.5 the bar was always at the top, and the file did not say so: an update does not move it.
fn keep_top_bar(raw: &mut Value) {
    let Some(raw) = raw.as_object_mut() else { return };
    for (key, v) in raw {
        let docks: Vec<&mut Value> = match (key.as_str(), v) { ("shared", v) => vec![v], ("screens", Value::Object(m)) => m.values_mut().collect(), _ => continue };
        for d in docks.into_iter().filter_map(Value::as_object_mut) {
            d.entry("edge").or_insert("top".into());
            d.entry("search").or_insert("right".into());
            // Up to 0.8.2, the search of the middle of the bar was always a field.
            // The one of the desktop too.
            let middle = d.get("search").is_some_and(|p| p == "center" || p == "desktop");
            d.entry("search_field").or_insert(middle.into());
        }
    }
}

/// Up to 0.7, linked docks shared everything, and the arrow of the notification icons had a place of its own.
fn unlink(raw: &mut Value) {
    let Some(raw) = raw.as_object_mut() else { return };
    if raw.remove("linked") == Some(true.into()) {
        let shared = raw.get("shared").cloned().unwrap_or_else(|| Value::Object(Map::new()));
        for d in raw.get_mut("screens").and_then(Value::as_object_mut).into_iter().flat_map(Map::values_mut) { *d = shared.clone() }
        raw.insert("same_apps".into(), true.into());
    }
    // A preset only holds settings that still exist.
    for p in raw.get_mut("presets").and_then(Value::as_object_mut).into_iter().flat_map(Map::values_mut) {
        if let Some(d) = p.get_mut("dock").and_then(Value::as_object_mut) { d.remove("tray"); d.remove("joined"); }
    }
}

/// Up to 0.11, the applications running in the background were listed under the date, unless asked otherwise.
/// Their button takes the place of the date, so that they stay as close and as visible.
fn own_button(raw: &mut Value) {
    fn move_out(d: &mut Map<String, Value>) {
        let date = d.get("date").cloned().unwrap_or_else(|| "right".into());
        d.insert("background".into(), date);
    }
    let under = |d: &Map<String, Value>| d.get("background").is_none_or(|b| b == "panel");
    let Some(raw) = raw.as_object_mut() else { return };
    for (key, v) in raw {
        match (key.as_str(), v) {
            ("shared", Value::Object(d)) if under(d) => move_out(d),
            ("screens", Value::Object(m)) => m.values_mut().filter_map(Value::as_object_mut).filter(|d| under(d)).for_each(move_out),
            // A preset without the setting leaves it as it is.
            ("presets", Value::Object(m)) => m.values_mut().filter_map(|p| p.get_mut("dock").and_then(Value::as_object_mut)).filter(|d| d.get("background").is_some_and(|b| b == "panel")).for_each(move_out),
            _ => {}
        }
    }
}

/// Up to 0.2.1 the settings file was written in French. Values never changed take the new, softer defaults.
// ponytail: delete once nobody runs 0.2.1 any more
fn from_french(old: Value) -> Value {
    fn dock(d: &Value) -> Value {
        let mut new = rename(d, &[("dock", "dock"), ("taille", "size"), ("loupe", "zoom"), ("verre", "opacity"), ("position", "position"),
            ("forme", "shape"), ("barre", "bar"), ("nom", "app_name"), ("auto", "auto_hide")]);
        if d["loupe"] == 160 { new["zoom"] = 125.into() }
        if d["verre"] == 30 { new["opacity"] = 45.into() }
        if d["lieux"] == false { new["folders"] = Value::Array(vec![]) }
        new["pins"] = d["epingles"].as_array().into_iter().flatten().map(|p| rename(p, &[("nom", "name"), ("lancer", "launch"), ("exe", "exe")])).collect();
        new
    }
    fn rename(from: &Value, keys: &[(&str, &str)]) -> Value {
        let word = |v: &Value| match v.as_str().unwrap_or("") {
            "bas" => "bottom".into(), "gauche" => "left".into(), "droite" => "right".into(), "douce" => "soft".into(), "ronde" => "round".into(), "carree" => "square".into(),
            "clair" => "light".into(), "sombre" => "dark".into(), "demander" => "ask".into(), "seules" => "auto".into(), "jamais" => "never".into(),
            _ => v.clone(),
        };
        keys.iter().filter_map(|(fr, en)| from.get(fr).map(|v| (en.to_string(), word(v)))).collect::<Map<_, _>>().into()
    }
    let mut new = rename(&old, &[("lies", "linked"), ("toutes", "all_windows"), ("theme", "theme"), ("icones_bureau", "desktop_icons"),
        ("mises_a_jour", "updates"), ("demarrage", "startup"), ("vue", "seen_version")]);
    new["shared"] = dock(&old["commun"]);
    new["screens"] = old["ecrans"].as_object().into_iter().flatten().map(|(k, d)| (k.clone(), dock(d))).collect::<Map<_, _>>().into();
    new
}

/// A copy with a few values changed. Refuses unknown names, lists and wrong types.
pub fn patched<T: Serialize + DeserializeOwned>(now: &T, values: &Map<String, Value>) -> Result<T, String> {
    let mut all = serde_json::to_value(now).map_err(|e| e.to_string())?;
    for (k, v) in values {
        match all.get_mut(k) {
            Some(old) if !old.is_array() && !old.is_object() => *old = v.clone(),
            _ => return Err(format!("unknown setting: {k}")),
        }
    }
    serde_json::from_value(all).map_err(|e| e.to_string())
}

fn path() -> io::Result<PathBuf> { Ok(shell::data_dir()?.join("config.json")) }

/// On first run, the dock takes over the applications pinned to the taskbar.
pub fn load() -> Config {
    let Ok(path) = path() else { return Config::default() };
    // Held for a moment by another program, such as an antivirus: this is not a first run.
    let mut bytes = fs::read(&path);
    for _ in 0..20 { if bytes.is_ok() || !path.exists() { break } std::thread::sleep(std::time::Duration::from_millis(100)); bytes = fs::read(&path); }
    if let Some(mut c) = bytes.as_ref().ok().and_then(|b| Config::parse(b).ok()) {
        // The prototype has no switch any more: nobody stays stuck with it.
        c.all_mut().for_each(|d| d.fuse = false);
        return c
    }
    let new = !path.exists();
    // Unreadable file: set it aside instead of overwriting it.
    let free = !path.exists() || fs::rename(&path, path.with_extension("json.broken")).is_ok();
    let mut c = Config { welcomed: !new, seen_version: env!("CARGO_PKG_VERSION").into(), ..Default::default() };
    // On its own thread: the shell sets COM up differently from the window thread.
    c.shared.pins = std::thread::spawn(apps::taskbar_pins).join().unwrap_or_default();
    // Still held: the settings in it are worth more than these.
    if free { let _ = c.save(); }
    c
}

pub fn check_rules() {
    // A screen keeps its own settings, and the applications of all docks may be the same.
    let mut c = Config::parse(b"{\"shared\":{\"size\":999}}").unwrap();
    assert_eq!(c.shared.size, 96);
    c.dock_mut("B").size = 40;
    assert_eq!((c.dock("A").size, c.dock("B").size), (96, 40));
    c.all_mut().for_each(|d| d.gap = 3);
    assert_eq!((c.dock("A").gap, c.dock("B").gap, c.dock("A").size, c.dock("B").size), (3, 3, 96, 40));
    let mut later = c.clone();
    later.dock_mut("A").folders.clear();
    assert!(later.welcome("C", "A") && later.apps("C").folders.is_empty() && !later.welcome("B", "A") && later.apps("B").folders.len() == 1);
    c.same_apps = true;
    c.apps_mut("B").folders.clear();
    assert_eq!((c.apps("A").folders.len(), c.apps("B").folders.len(), c.dock("B").folders.len()), (0, 0, 1));
    // Docks linked in 0.7 stay alike, and a preset of 0.7 can still be applied.
    let c = Config::parse(br#"{"linked":true,"shared":{"size":44},"screens":{"B":{"size":60}},"presets":{"p":{"dock":{"tray":"left","size":30}}}}"#).unwrap();
    assert!(c.same_apps && c.dock("B").size == 44 && patched(c.dock("B"), &c.presets["p"].dock).is_ok());
    let c = Config::parse(b"{\"shared\":{\"size\":999}}").unwrap();
    assert!(Config::parse(b"{\"shared\":").is_err());
    assert_eq!(Config::parse(br#"{"accent":"red"}"#).unwrap().accent, ACCENT);
    // The settings page can only change known values, of the right type.
    let patch = |t: &str| patched(&c.shared, &serde_json::from_str(t).unwrap());
    assert_eq!(patch("{\"size\":44,\"position\":\"left\"}").unwrap().size, 44);
    for bad in ["{\"nope\":1}", "{\"size\":\"big\"}", "{\"position\":\"middle\"}", "{\"pins\":[]}"] { assert!(patch(bad).is_err(), "{bad}") }
    // The order of the elements: none is lost, none is there twice, and settings without one keep the usual one.
    let order = |t: &str| { let mut d = patch(&format!("{{\"order\":\"{t}\"}}")).unwrap(); d.sanitize(); d };
    assert!(c.shared.order.is_empty() && order("").order.is_empty() && !order("").search_first());
    assert_eq!(order("sound nope music sound").order, "sound music search background net display date");
    assert!(order("date search").search_first() && !order("music").search_first());
    // On a side, only the middle. A closed player keeps its place among the icons that were dragged.
    let mut side = patch("{\"position\":\"right\",\"align\":\"end\"}").unwrap();
    side.sanitize();
    assert_eq!(side.align, Align::Center);
    let keys = |l: &str| l.split(' ').map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(arranged(&keys("a music | b gone"), keys("b a |")), keys("b gone a music |"));
    assert_eq!(arranged(&[], keys("a b")), keys("a b"));
    assert!(Config::parse(br#"{"shared":{"search":"center","edge":"top"}}"#).unwrap().shared.search_field && !c.shared.search_field);
    // Settings of 0.7 keep File Explorer, the Recycle Bin and a centred dock. In one piece, the dock takes the bar to the top.
    assert!(c.shared.explorer && c.shared.trash && c.shared.align == Align::Center && c.shared.background == Place::Right);
    // The applications that were listed under the date follow it, those placed elsewhere stay, and old presets still apply.
    let c = Config::parse(br#"{"shared":{"background":"panel","date":"dock"},"screens":{"B":{"background":"left","date":"dock"},"C":{"date":"hidden"}},"presets":{"p":{"dock":{"background":"panel","date":"right"}}}}"#).unwrap();
    assert_eq!((c.shared.background, c.dock("B").background, c.dock("C").background), (Place::Dock, Place::Left, Place::Hidden));
    assert_eq!(patched(c.dock("B"), &c.presets["p"].dock).map(|d| d.background), Ok(Place::Right));
    assert_eq!(patch("{\"position\":\"top\",\"edge\":\"one\"}").map(|d| (d.up(), d.one())), Ok((true, true)));
    assert_eq!(patch("{\"position\":\"top\",\"edge\":\"top\"}").map(|d| (d.up(), d.low())), Ok((false, false)));
    let old = br#"{"lies":false,"theme":"sombre","mises_a_jour":"seules","demarrage":true,"vue":"0.2.1","commun":{"taille":44,"loupe":160,"verre":60,"position":"gauche","lieux":false,
        "epingles":[{"nom":"A","lancer":"a.lnk","exe":"a.exe"}]},"ecrans":{"X":{"dock":false,"auto":true}}}"#;
    let c = Config::parse(old).unwrap();
    assert!(!c.same_apps && c.startup && c.theme == Theme::Dark && c.updates == Updates::Auto && c.seen_version == "0.2.1");
    assert_eq!((c.shared.size, c.shared.zoom, c.shared.opacity, c.shared.position, c.shared.folders.len()), (44, 125, 60, Position::Left, 0));
    assert_eq!(c.shared.pins, [Pin { name: "A".into(), launch: "a.lnk".into(), exe: "a.exe".into() }]);
    // Only a bar at the top shares a title bar, and only when asked.
    let fuses = |t: &str| Config::parse(t.as_bytes()).unwrap().shared.fuses();
    assert!(fuses(r#"{"shared":{"fuse":true,"edge":"top"}}"#) && !fuses(r#"{"shared":{"edge":"top"}}"#));
    assert!(!fuses(r#"{"shared":{"fuse":true,"edge":"one"}}"#) && !fuses(r#"{"shared":{"fuse":true,"edge":"top","position":"top"}}"#));
    // Off the screen from its own menu.
    let mut d = DockCfg::default();
    d.hide("net"); d.hide("icy");
    assert_eq!((d.net, d.icy), (Place::Hidden, Place::Left));
    // A new dock is in one piece, an updated one keeps its top bar.
    assert!(DockCfg::default().one());
    assert_eq!((c.shared.edge, c.screens["X"].edge, c.shared.search), (Edge::Top, Edge::Top, Place::Right));
    assert_eq!(Config::parse(br#"{"shared":{"edge":"near","position":"left"}}"#).map(|c| (c.shared.low(), c.shared.together(), c.shared.one())).unwrap(), (true, false, false));
    assert!(!c.screens["X"].dock && c.screens["X"].auto_hide && c.screens["X"].folders.len() == 1);
}
