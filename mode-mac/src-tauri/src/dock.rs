//! Un dock par écran : où il est, ce qu'il montre, ce que font ses clics.
use crate::{apps, config::{self, Config, Pin, Position}, glass, shell, warn};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::{atomic::Ordering, Mutex, MutexGuard},
    time::Duration,
};
use tauri::{ipc::Response, AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW},
    UI::{
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT},
        WindowsAndMessaging::{GetCursorPos, EDD_GET_DEVICE_INTERFACE_NAME},
    },
};

/// Profondeur de la fenêtre des icônes : le dock, la loupe, l'étiquette et le menu.
const BAND: i32 = 300;
const TRASH: &str = "shell:RecycleBinFolder";
const DOWNLOADS: &str = "shell:Downloads";

type Rect = (i32, i32, i32, i32);

#[derive(Clone, PartialEq)]
struct Screen { id: String, device: String, label: String, rect: Rect, scale: f64 }

#[derive(Clone, Serialize)]
struct Item {
    cle: String,
    nom: String,
    /// app, lieu ou mode
    genre: &'static str,
    ouvertes: usize,
    actif: bool,
    epingle: bool,
    #[serde(skip)]
    lancer: String,
    #[serde(skip)]
    fenetres: Vec<isize>,
}

#[derive(Default)]
struct State {
    cfg: Config,
    screens: Vec<Screen>,
    items: HashMap<String, Vec<Item>>,
    /// Dernier contenu envoyé à chaque page : on n'envoie que ce qui change.
    sent: HashMap<String, String>,
    /// Zone cliquable de chaque dock, à l'écran.
    hit: HashMap<String, Rect>,
    /// Où doit être chaque fenêtre de dock, et l'espace déjà réservé pour elle.
    spots: HashMap<String, (isize, i32, i32)>,
    reserved: HashMap<String, (u32, Rect)>,
    /// Docks effacés devant une application en plein écran.
    full: HashSet<String>,
    names: HashMap<String, String>,
}

pub struct Docks(Mutex<State>);

impl Docks {
    pub fn load() -> Self { Self(Mutex::new(State { cfg: config::load(), ..Default::default() })) }
    fn get(&self) -> MutexGuard<'_, State> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
}

/// Identifiant matériel de l'écran : il ne change pas quand Windows renumérote.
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
        let label = format!("dock-{}", id.chars().filter(char::is_ascii_alphanumeric).collect::<String>());
        let (p, s) = (m.position(), m.size());
        Screen { id, device, label, rect: (p.x, p.y, s.width as i32, s.height as i32), scale: m.scale_factor() }
    }).collect()
}

/// Met les docks en accord avec les écrans, les réglages et l'état du mode. Sur le fil principal.
pub fn apply(app: &AppHandle) {
    let (now, docks) = (screens(app), app.state::<Docks>());
    // Écrans en veille : Windows n'en annonce parfois aucun. On attend leur retour.
    if now.is_empty() { return }
    let gone: Vec<Screen> = {
        let mut s = docks.get();
        let old = mem::replace(&mut s.screens, now.clone());
        old.into_iter().filter(|o| !now.iter().any(|n| n.label == o.label)).collect()
    };
    for s in gone {
        glass::remove(&s.label);
        if let Some(w) = app.get_webview_window(&s.label) { let _ = w.destroy(); }
        let mut st = docks.get();
        st.hit.remove(&s.label);
        st.sent.remove(&s.label);
        st.items.remove(&s.label);
        st.spots.remove(&s.label);
        st.reserved.remove(&s.label);
    }
    for s in &now {
        if let Err(e) = place_dock(app, s) { eprintln!("dock {} : {e}", s.device) }
    }
    show(app);
}

fn place_dock(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let cfg = app.state::<Docks>().get().cfg.dock(&s.id).clone();
    let win = match app.get_webview_window(&s.label) {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, &s.label, WebviewUrl::App("dock.html".into()))
            .title("Mode Mac").decorations(false).transparent(true).shadow(false)
            .always_on_top(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible(false)
            .build()?,
    };
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let ((x, y, w, h), band) = (s.rect, px(BAND));
    let (bx, by, bw, bh) = match cfg.position {
        Position::Bas => (x, y + h - band, w, band),
        Position::Gauche => (x, y, band, h),
        Position::Droite => (x + w - band, y, band, h),
    };
    // Deux fois : Windows peut corriger la taille en changeant d'écran.
    for _ in 0..2 {
        win.set_position(PhysicalPosition::new(bx, by))?;
        win.set_size(PhysicalSize::new(bw as u32, bh as u32))?;
    }
    win.set_ignore_cursor_events(true)?;
    let icons = win.hwnd()?.0 as isize;
    app.state::<Docks>().get().spots.insert(s.label.clone(), (icons, bx, by));
    // Sans verre, le dock reste utilisable : on le signale et on continue.
    if let Err(e) = glass::prepare(&s.label, cfg.verre as f32 / 100.0, 20.0 * s.scale as f32) { eprintln!("verre : {e}") }
    if let Some(owner) = glass::hwnd(&s.label) {
        if shell::is_active() && cfg.dock {
            let t = px(cfg.taille as i32 + 32); // le dock et sa marge, des deux côtés
            let (edge, band) = match cfg.position {
                Position::Bas => (ABE_BOTTOM, (x, y + h - t, x + w, y + h)),
                Position::Gauche => (ABE_LEFT, (x, y, x + t, y + h)),
                Position::Droite => (ABE_RIGHT, (x + w - t, y, x + w, y + h)),
            };
            // Seulement si ça change : chaque réservation fait bouger les fenêtres de l'écran.
            let old = app.state::<Docks>().get().reserved.insert(s.label.clone(), (edge, band));
            if old != Some((edge, band)) { shell::reserve(owner, edge, RECT { left: band.0, top: band.1, right: band.2, bottom: band.3 }) }
        } else {
            app.state::<Docks>().get().reserved.remove(&s.label);
            shell::release(owner);
        }
    }
    let _ = win.eval("window.replacer && replacer()"); // le verre suit la fenêtre
    Ok(())
}

/// Affiche chaque dock s'il doit l'être : mode actif, dock allumé, pas de plein écran devant.
fn show(app: &AppHandle) {
    let active = shell::is_active();
    let wanted: Vec<(String, bool)> = {
        let s = app.state::<Docks>();
        let s = s.get();
        s.screens.iter().map(|x| (x.label.clone(), active && s.cfg.dock(&x.id).dock && !s.full.contains(&x.label))).collect()
    };
    for (label, on) in wanted {
        if let Some(w) = app.get_webview_window(&label) { let _ = if on { w.show() } else { w.hide() }; }
        glass::show(&label, on);
    }
}

fn items(cfg: &Config, screen: &Screen, wins: &[apps::Win], front: isize, names: &mut HashMap<String, String>) -> Vec<Item> {
    let here: Vec<&apps::Win> = wins.iter().filter(|w| cfg.toutes || w.ecran == screen.device).collect();
    let mut used = HashSet::new();
    let mut list: Vec<Item> = cfg.dock(&screen.id).epingles.iter().map(|p| {
        let mine: Vec<isize> = here.iter().filter(|w| apps::same_app(&p.exe, &w.exe)).map(|w| w.hwnd).collect();
        used.extend(mine.iter().copied());
        Item { cle: p.exe.clone(), nom: p.nom.clone(), genre: "app", ouvertes: mine.len(), actif: mine.contains(&front), epingle: true, lancer: p.lancer.clone(), fenetres: mine }
    }).collect();
    // Puis les applications ouvertes mais non épinglées, dans un ordre stable.
    let mut others: Vec<Item> = vec![];
    for w in here.iter().filter(|w| !used.contains(&w.hwnd)) {
        let key = apps::stable_exe(&w.exe);
        match others.iter_mut().find(|i| i.cle == key) {
            Some(i) => { i.ouvertes += 1; i.actif |= w.hwnd == front; i.fenetres.push(w.hwnd) }
            None => {
                let nom = names.entry(key.clone()).or_insert_with(|| apps::name_of(&key)).clone();
                others.push(Item { cle: key.clone(), nom, genre: "app", ouvertes: 1, actif: w.hwnd == front, epingle: false, lancer: key, fenetres: vec![w.hwnd] });
            }
        }
    }
    others.sort_by(|a, b| a.nom.to_lowercase().cmp(&b.nom.to_lowercase()).then(a.cle.cmp(&b.cle)));
    list.append(&mut others);
    for (cle, nom, genre) in [(DOWNLOADS, "Téléchargements", "lieu"), (TRASH, "Corbeille", "lieu"), ("mode", "Mode Mac", "mode")] {
        list.push(Item { cle: cle.into(), nom: nom.into(), genre, ouvertes: 0, actif: false, epingle: true, lancer: cle.into(), fenetres: vec![] });
    }
    list
}

/// Relit les fenêtres ouvertes et prévient les pages concernées.
pub fn refresh(app: &AppHandle) {
    let (wins, front) = (apps::windows(), apps::foreground());
    let mut send = vec![];
    let changed = {
        let docks = app.state::<Docks>();
        let mut guard = docks.get();
        let s = &mut *guard;
        for sc in &s.screens {
            let list = items(&s.cfg, sc, &wins, front, &mut s.names);
            let mut cfg = serde_json::to_value(s.cfg.dock(&sc.id)).unwrap_or_default();
            if let Some(c) = cfg.as_object_mut() { c.remove("epingles"); }
            let json = serde_json::json!({ "cfg": cfg, "lies": s.cfg.lies, "toutes": s.cfg.toutes, "icones": list }).to_string();
            s.items.insert(sc.label.clone(), list);
            if s.sent.get(&sc.label) != Some(&json) { send.push((sc.label.clone(), json.clone())); s.sent.insert(sc.label.clone(), json); }
        }
        // La fenêtre la plus en avant d'un écran le remplit : le dock s'efface, même si on clique sur l'autre écran.
        let next: HashSet<String> = s.screens.iter()
            .filter(|sc| wins.iter().find(|w| w.ecran == sc.device).is_some_and(|w| w.plein))
            .map(|sc| sc.label.clone()).collect();
        let changed = next != s.full;
        s.full = next;
        changed
    };
    for (label, json) in send {
        if let Some(w) = app.get_webview_window(&label) { let _ = w.eval(format!("window.etat && etat({json})")); }
    }
    if changed { let h = app.clone(); let _ = app.run_on_main_thread(move || show(&h)); }
}

/// La page est chargée : on lui renvoie tout.
#[tauri::command]
pub async fn pret(app: AppHandle, win: WebviewWindow) {
    app.state::<Docks>().get().sent.remove(win.label());
    refresh(&app);
}

/// La page donne le rectangle du verre et sa zone cliquable, en pixels physiques dans sa fenêtre.
#[tauri::command]
pub fn place(app: AppHandle, win: WebviewWindow, verre: Rect, zone: Rect) -> Result<(), String> {
    let o = win.outer_position().map_err(|e| e.to_string())?;
    let icons = win.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let at = |r: Rect| (o.x + r.0, o.y + r.1, r.2, r.3);
    app.state::<Docks>().get().hit.insert(win.label().into(), at(zone));
    let (label, g) = (win.label().to_owned(), at(verre));
    win.run_on_main_thread(move || {
        if let Err(e) = glass::place(&label, icons, g.0, g.1, g.2, g.3) { eprintln!("verre : {e}") }
    }).map_err(|e| e.to_string())
}

fn find(app: &AppHandle, label: &str, cle: &str) -> Result<Item, String> {
    app.state::<Docks>().get().items.get(label).and_then(|l| l.iter().find(|i| i.cle == cle)).cloned().ok_or_else(|| "icône inconnue".into())
}

#[tauri::command]
pub async fn icone(app: AppHandle, win: WebviewWindow, cle: String) -> Result<Response, String> {
    // La page ne peut demander que l'icône d'un élément de son dock.
    let i = find(&app, win.label(), &cle)?;
    apps::icon(&i.lancer).map(Response::new).map_err(|e| e.to_string())
}

/// Un clic dans le dock ou dans son menu.
#[tauri::command]
pub fn agir(app: AppHandle, win: WebviewWindow, cle: String, action: String) -> Result<(), String> {
    let i = find(&app, win.label(), &cle)?;
    match (i.genre, action.as_str()) {
        ("mode", "ouvrir") => crate::toggle(app),
        ("mode", "lier") => change(&app, |c, _| c.lies = !c.lies, &win),
        ("mode", "toutes") => change(&app, |c, _| c.toutes = !c.toutes, &win),
        ("app", "ouvrir") if !i.fenetres.is_empty() => {
            // Comme la barre Windows : devant, réduite, ou la suivante s'il y en a plusieurs.
            if !i.fenetres.contains(&apps::foreground()) { apps::focus(i.fenetres[0]) }
            else if i.fenetres.len() == 1 { apps::minimize(i.fenetres[0]) }
            else { apps::focus(*i.fenetres.last().unwrap()) }
        }
        (_, "ouvrir") | ("app", "nouvelle") => {
            std::thread::spawn(move || if let Err(e) = apps::launch(&i.lancer) { warn(format!("{} : {e}", i.nom)) });
        }
        ("app", "fermer") => i.fenetres.iter().for_each(|&h| apps::close(h)),
        ("app", "epingler") if !i.epingle => {
            let pin = Pin { nom: i.nom, lancer: i.lancer, exe: i.cle };
            change(&app, move |c, id| c.dock_mut(id).epingles.push(pin), &win)
        }
        ("app", "detacher") => change(&app, move |c, id| c.dock_mut(id).epingles.retain(|p| p.exe != cle), &win),
        _ => return Err("action inconnue".into()),
    }
    Ok(())
}

/// Modifie les réglages, les enregistre et les applique.
fn change(app: &AppHandle, edit: impl FnOnce(&mut Config, &str), win: &WebviewWindow) {
    let saved = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        let Some(id) = s.screens.iter().find(|x| x.label == win.label()).map(|x| x.id.clone()) else { return };
        edit(&mut s.cfg, &id);
        s.cfg.save()
    };
    if let Err(e) = saved { warn(format!("Réglage appliqué mais pas enregistré.\n{e}")) }
    apply(app);
    refresh(app);
}

/// Suit les fenêtres ouvertes, les écrans et les barres que l'Explorateur ramènerait.
// ponytail: relecture toutes les 300 ms ; des crochets d'événements si le délai ou le coût gêne
pub fn watch_windows(app: AppHandle) {
    apps::com();
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut again = glass::SCREENS_CHANGED.swap(false, Ordering::Relaxed);
        if shell::is_active() {
            let docks = app.state::<Docks>();
            // Barres revenues : l'Explorateur a peut-être redémarré et oublié l'espace réservé.
            if shell::rehide() { docks.get().reserved.clear(); again = true }
            // Windows décale les fenêtres quand l'espace libre change : le dock revient à sa place.
            again |= docks.get().spots.values().any(|&(h, x, y)| apps::corner(h).is_some_and(|c| c != (x, y)));
        }
        if again {
            let h = app.clone();
            let _ = app.run_on_main_thread(move || apply(&h));
        }
        if !shell::is_active() { continue }
        refresh(&app);
    }
}

/// Hors du dock, la fenêtre transparente laisse passer les clics.
// ponytail: sondage toutes les 15 ms ; un crochet souris si la mesure montre un coût
pub fn watch_mouse(app: AppHandle) {
    let mut over: HashMap<String, bool> = HashMap::new();
    loop {
        std::thread::sleep(Duration::from_millis(if shell::is_active() { 15 } else { 100 }));
        if !shell::is_active() { continue }
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } == 0 { continue }
        let zones: Vec<_> = app.state::<Docks>().get().hit.iter().map(|(k, r)| (k.clone(), *r)).collect();
        for (label, (x, y, w, h)) in zones {
            let inside = p.x >= x && p.x < x + w && p.y >= y && p.y < y + h;
            if over.insert(label.clone(), inside) != Some(inside) {
                let Some(win) = app.get_webview_window(&label) else { continue };
                let _ = win.set_ignore_cursor_events(!inside);
                if !inside { let _ = win.eval("window.sortir && sortir()"); }
            }
        }
    }
}
