//! What a dock holds: its icons, their order and their dots.
use super::*;

#[derive(Clone, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// app, file, folder, trash, icy, or a name of `config::ELEMENTS`
    pub kind: &'static str,
    pub count: usize,
    pub(super) active: bool,
    pub pinned: bool,
    /// The dock goes away while this application is maximised.
    pub(super) hides: bool,
    /// The number on its dot, when Windows gives it.
    pub(super) badge: usize,
    /// Something not read, with or without a number.
    pub(super) dot: bool,
    /// The badge the application drew on its taskbar button, by its number; 0 without one.
    pub(super) drawn: u32,
    /// The line of the dock is just before this one.
    pub(super) split: bool,
    /// Right-hand part: File Explorer, your folders and the Recycle Bin.
    pub(super) right: bool,
    #[serde(skip)]
    pub launch: String,
    #[serde(skip)]
    pub windows: Vec<isize>,
    /// Its windows on the other screens, when this dock counts none: a click shows them.
    pub(super) elsewhere: Vec<isize>,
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

pub(super) fn showing(shown: &HashMap<isize, String>, places: &HashMap<String, String>, folder: &str) -> Vec<isize> {
    let Some(place) = places.get(folder) else { return vec![] };
    shown.iter().filter(|(_, p)| p.eq_ignore_ascii_case(place)).map(|(h, _)| *h).collect()
}

pub(super) fn items(cfg: &Config, screen: &Screen, wins: &[apps::Win], front: isize, track: Option<&Track>, names: &mut HashMap<String, String>, folder: impl Fn(&str) -> Vec<isize>) -> Vec<Item> {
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
pub(super) fn elements(own: &DockCfg) -> Vec<Item> {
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
pub(super) fn placed(mut list: Vec<Item>, order: &[String]) -> Vec<Item> {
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
pub(super) fn badge(list: &mut [Item], on: bool, marks: &[taskbar::Mark]) {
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
