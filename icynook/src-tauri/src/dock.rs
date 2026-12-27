//! Un dock et une barre du haut par écran : où ils sont, ce qu'ils montrent, ce que font les clics du dock.
use crate::{update::Update, apps, desktop, config::{self, Config, Pin, Position, Theme}, glass, settings, shell, status::{self, Status}, warn};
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
        Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP},
        WindowsAndMessaging::{GetCursorPos, EDD_GET_DEVICE_INTERFACE_NAME},
    },
};

/// Profondeur de la fenêtre des icônes : le dock, la loupe, l'étiquette et le menu.
const BAND: i32 = 300;
/// Barre du haut : sa hauteur, puis celle de sa fenêtre, menus compris.
const BAR: i32 = 28;
const BAR_BAND: i32 = 340;
const TRASH: &str = "shell:RecycleBinFolder";
const DOWNLOADS: &str = "shell:Downloads";

type Rect = (i32, i32, i32, i32);

#[derive(Clone, PartialEq)]
pub struct Screen { pub id: String, device: String, pub label: String, pub bar: String, pub rect: Rect, pub scale: f64 }

impl Screen {
    /// « Écran 1 », avec le numéro que Windows lui donne.
    pub fn name(&self) -> String { format!("Écran {}", self.device.trim_start_matches(|c: char| !c.is_ascii_digit())) }
}

#[derive(Clone, Serialize)]
pub struct Item {
    pub cle: String,
    pub nom: String,
    /// app, lieu ou mode
    pub genre: &'static str,
    ouvertes: usize,
    actif: bool,
    epingle: bool,
    #[serde(skip)]
    pub lancer: String,
    #[serde(skip)]
    pub fenetres: Vec<isize>,
}

impl From<&Pin> for Item {
    fn from(p: &Pin) -> Self {
        Self { cle: p.exe.clone(), nom: p.nom.clone(), genre: "app", ouvertes: 0, actif: false, epingle: true, lancer: p.lancer.clone(), fenetres: vec![] }
    }
}

#[derive(Default)]
pub struct State {
    pub cfg: Config,
    pub screens: Vec<Screen>,
    pub items: HashMap<String, Vec<Item>>,
    /// Dernier contenu envoyé à chaque page : on n'envoie que ce qui change.
    pub sent: HashMap<String, String>,
    /// Zone cliquable de chaque dock, à l'écran.
    hit: HashMap<String, Rect>,
    /// Où doit être chaque fenêtre de dock, et l'espace déjà réservé pour elle.
    spots: HashMap<String, (isize, i32, i32)>,
    reserved: HashMap<String, (u32, Rect)>,
    /// Docks effacés devant une application en plein écran.
    pub full: HashSet<String>,
    names: HashMap<String, String>,
    /// Fenêtre la plus en avant de chaque écran, par barre.
    front: HashMap<String, isize>,
    status: Status,
    /// Fenêtre des réglages : écrans dont on règle le dock, et applications qu'elle propose.
    pub edited: Vec<String>,
    pub known: Vec<Pin>,
    pub maj: Update,
}

impl State {
    /// Où sont les docks, à l'écran : gauche, haut, largeur, hauteur.
    pub fn dock_zones(&self) -> Vec<Rect> {
        self.screens.iter().filter(|x| self.cfg.dock(&x.id).dock).filter_map(|x| self.hit.get(&x.label)).copied().collect()
    }
}

pub struct Docks(Mutex<State>);

impl Docks {
    pub fn load() -> Self { Self(Mutex::new(State { cfg: config::load(), ..Default::default() })) }
    pub fn get(&self) -> MutexGuard<'_, State> { self.0.lock().unwrap_or_else(|e| e.into_inner()) }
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
        let short: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
        let (p, s) = (m.position(), m.size());
        Screen { id, device, label: format!("dock-{short}"), bar: format!("bar-{short}"), rect: (p.x, p.y, s.width as i32, s.height as i32), scale: m.scale_factor() }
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
    for label in gone.into_iter().flat_map(|s| [s.label, s.bar]) {
        glass::remove(&label);
        if let Some(w) = app.get_webview_window(&label) { let _ = w.destroy(); }
        let mut st = docks.get();
        st.hit.remove(&label);
        st.sent.remove(&label);
        st.items.remove(&label);
        st.spots.remove(&label);
        st.reserved.remove(&label);
        st.front.remove(&label);
    }
    for s in &now {
        if let Err(e) = place_bar(app, s).and_then(|_| place_dock(app, s)) { eprintln!("écran {} : {e}", s.device) }
    }
    show(app);
    let icons = docks.get().cfg.icones_bureau;
    shell::show_desk(icons);
}

/// Une fenêtre transparente posée au bord d'un écran, avec son verre et l'espace qu'elle réserve.
struct Surface<'a> { label: &'a str, page: &'a str, window: Rect, opacity: f32, radius: f32, reserve: Option<(u32, Rect)> }

fn place_bar(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let (on, partout) = { let d = app.state::<Docks>(); let d = d.get(); (shell::is_active() && d.cfg.dock(&s.id).barre, d.cfg.verre_partout) };
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let (x, y, w, _) = s.rect;
    // Plus opaque que le dock : on y lit du texte.
    settle(app, Surface {
        label: &s.bar, page: "bar.html", window: (x, y, w, px(BAR_BAND)), opacity: if partout { 0.68 } else { 1.0 }, radius: 0.0,
        reserve: on.then_some((ABE_TOP, (x, y, x + w, y + px(BAR)))),
    })
}

fn place_dock(app: &AppHandle, s: &Screen) -> tauri::Result<()> {
    let cfg = app.state::<Docks>().get().cfg.dock(&s.id).clone();
    let px = |v: i32| (v as f64 * s.scale).round() as i32;
    let ((x, y, w, h), band) = (s.rect, px(BAND));
    let t = px(cfg.taille as i32 + 32); // le dock et sa marge, des deux côtés
    let (window, reserve) = match cfg.position {
        Position::Bas => ((x, y + h - band, w, band), (ABE_BOTTOM, (x, y + h - t, x + w, y + h))),
        Position::Gauche => ((x, y, band, h), (ABE_LEFT, (x, y, x + t, y + h))),
        Position::Droite => ((x + w - band, y, band, h), (ABE_RIGHT, (x + w - t, y, x + w, y + h))),
    };
    settle(app, Surface {
        label: &s.label, page: "dock.html", window, opacity: cfg.verre as f32 / 100.0, radius: 20.0 * s.scale as f32,
        reserve: (shell::is_active() && cfg.dock && !cfg.auto).then_some(reserve),
    })
}

fn settle(app: &AppHandle, s: Surface) -> tauri::Result<()> {
    let win = match app.get_webview_window(s.label) {
        Some(w) => w,
        None => WebviewWindowBuilder::new(app, s.label, WebviewUrl::App(s.page.into()))
            .title("Icynook").decorations(false).transparent(true).shadow(false)
            .always_on_top(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible(false)
            .build()?,
    };
    let (x, y, w, h) = s.window;
    // Deux fois : Windows peut corriger la taille en changeant d'écran.
    for _ in 0..2 {
        win.set_position(PhysicalPosition::new(x, y))?;
        win.set_size(PhysicalSize::new(w as u32, h as u32))?;
    }
    win.set_ignore_cursor_events(true)?;
    let docks = app.state::<Docks>();
    let hwnd = win.hwnd()?.0 as isize;
    docks.get().spots.insert(s.label.into(), (hwnd, x, y));
    let dark = docks.get().cfg.theme == Theme::Sombre;
    // Sans verre, le dock reste utilisable : on le signale et on continue.
    if let Err(e) = glass::prepare(s.label, s.opacity, s.radius, dark) { eprintln!("verre : {e}") }
    if let Some(owner) = glass::hwnd(s.label) {
        // Seulement si ça change : chaque réservation fait bouger les fenêtres de l'écran.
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
    let _ = win.eval("window.replacer && replacer()"); // le verre suit la fenêtre
    Ok(())
}

/// Affiche docks et barres s'ils doivent l'être : mode actif, allumés, pas de plein écran devant.
/// Le dock de l'écran principal laisse aussi sa place à la barre Windows quand on la demande.
fn show(app: &AppHandle) {
    let active = shell::is_active();
    let wanted: Vec<(String, bool)> = {
        let s = app.state::<Docks>();
        let s = s.get();
        let peek = active && shell::peeking().is_some();
        s.screens.iter().flat_map(|x| {
            let (cfg, free) = (s.cfg.dock(&x.id), active && !s.full.contains(&x.label));
            let main = (x.rect.0, x.rect.1) == (0, 0); // l'écran principal est toujours à l'origine
            [(x.label.clone(), free && cfg.dock && !(peek && main)), (x.bar.clone(), free && cfg.barre)]
        }).collect()
    };
    for (label, on) in wanted {
        if let Some(w) = app.get_webview_window(&label) { let _ = if on { w.show() } else { w.hide() }; }
        glass::show(&label, on);
    }
}

fn items(cfg: &Config, screen: &Screen, wins: &[apps::Win], front: isize, settings: Option<isize>, names: &mut HashMap<String, String>) -> Vec<Item> {
    let here: Vec<&apps::Win> = wins.iter().filter(|w| cfg.toutes || w.ecran == screen.device).collect();
    let mut used = HashSet::new();
    let mut list: Vec<Item> = cfg.dock(&screen.id).epingles.iter().map(|p| {
        let mine: Vec<isize> = here.iter().filter(|w| apps::same_app(&p.exe, &w.exe)).map(|w| w.hwnd).collect();
        used.extend(mine.iter().copied());
        Item { ouvertes: mine.len(), actif: mine.contains(&front), fenetres: mine, ..p.into() }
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
    for (cle, nom, genre) in [(DOWNLOADS, "Téléchargements", "lieu"), (TRASH, "Corbeille", "lieu"), ("mode", "Réglages", "mode")] {
        if genre == "lieu" && !cfg.dock(&screen.id).lieux { continue }
        let win = settings.filter(|_| genre == "mode");
        list.push(Item { cle: cle.into(), nom: nom.into(), genre, ouvertes: win.iter().count(), actif: win == Some(front), epingle: true, lancer: cle.into(), fenetres: vec![] });
    }
    list
}

/// La fenêtre la plus en avant d'un écran le remplit : le dock s'efface, même si on clique sur l'autre écran.
/// Avant tout le reste, qui peut être lent quand un jeu démarre.
fn hide_behind_full(app: &AppHandle, wins: &[apps::Win]) {
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let next: HashSet<String> = s.screens.iter()
        .filter(|sc| wins.iter().find(|w| w.ecran == sc.device).is_some_and(|w| w.plein))
        .map(|sc| sc.label.clone()).collect();
    if next == s.full { return }
    s.full = next;
    drop(s);
    let h = app.clone();
    let _ = app.run_on_main_thread(move || show(&h));
}

/// Cherche le nom des applications jamais vues, sans tenir le verrou : lire un gros programme prend du temps.
fn name_new(app: &AppHandle, wins: &[apps::Win]) {
    let docks = app.state::<Docks>();
    let keys: HashSet<String> = wins.iter().map(|w| apps::stable_exe(&w.exe)).collect();
    let new: Vec<String> = { let s = docks.get(); keys.into_iter().filter(|k| !s.names.contains_key(k)).collect() };
    for k in new {
        let name = apps::name_of(&k);
        docks.get().names.insert(k, name);
    }
}

/// Relit les fenêtres ouvertes et prévient les pages concernées.
pub fn refresh(app: &AppHandle) {
    let (wins, front) = (apps::windows(), apps::foreground());
    hide_behind_full(app, &wins);
    let settings = app.get_webview_window(settings::LABEL).and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
    name_new(app, &wins);
    let mut send = vec![];
    {
        let docks = app.state::<Docks>();
        let mut guard = docks.get();
        let s = &mut *guard;
        for sc in &s.screens {
            let list = items(&s.cfg, sc, &wins, front, settings, &mut s.names);
            let mut cfg = serde_json::to_value(s.cfg.dock(&sc.id)).unwrap_or_default();
            if let Some(c) = cfg.as_object_mut() { c.remove("epingles"); }
            let json = serde_json::json!({ "cfg": cfg, "lies": s.cfg.lies, "toutes": s.cfg.toutes, "theme": s.cfg.theme, "cadre": s.edited.contains(&sc.id), "icones": list }).to_string();
            // L'application la plus en avant de cet écran, même si on travaille sur l'autre.
            let top = wins.iter().find(|w| w.ecran == sc.device && !w.reduite).map(|w| w.hwnd);
            let app_name = top.and_then(|h| list.iter().find(|i| i.fenetres.contains(&h))).map(|i| (i.nom.clone(), i.fenetres.len()));
            match top { Some(h) => { s.front.insert(sc.bar.clone(), h); } None => { s.front.remove(&sc.bar); } }
            let bar = serde_json::json!({
                "app": app_name.as_ref().map(|a| &a.0), "fenetres": app_name.as_ref().map_or(0, |a| a.1),
                "agrandie": top.is_some_and(apps::is_maximized), "active": top == Some(front),
                "nom": s.cfg.dock(&sc.id).nom, "lies": s.cfg.lies, "toutes": s.cfg.toutes, "theme": s.cfg.theme, "statut": s.status, "maj": s.maj.dispo.as_ref().map(|f| &f.version),
            }).to_string();
            s.items.insert(sc.label.clone(), list);
            for (label, json) in [(&sc.label, json), (&sc.bar, bar)] {
                if s.sent.get(label) != Some(&json) { send.push((label.clone(), json.clone())); s.sent.insert(label.clone(), json); }
            }
        }
    }
    for (label, json) in send {
        if let Some(w) = app.get_webview_window(&label) { let _ = w.eval(format!("window.etat && etat({json})")); }
    }
    settings::push(app);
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
        ("mode", "ouvrir") => settings::open(app, Some(win.label().into()), ""),
        ("mode", "windows") => crate::toggle(app),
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

/// L'application la plus en avant de l'écran de cette barre, et sa fenêtre.
pub fn front(app: &AppHandle, bar: &str) -> Option<(Item, isize)> {
    let docks = app.state::<Docks>();
    let s = docks.get();
    let h = *s.front.get(bar)?;
    let dock = &s.screens.iter().find(|x| x.bar == bar)?.label;
    Some((s.items.get(dock)?.iter().find(|i| i.fenetres.contains(&h))?.clone(), h))
}

/// Rend un instant la barre Windows, à la place du dock principal. Sur le fil principal.
pub fn peek(app: &AppHandle) {
    let Some(h) = shell::peek() else { return };
    show(app);
    apps::focus(h as isize);
}

/// Modifie les réglages depuis un dock ou une barre. `edit` reçoit l'écran concerné.
pub fn change(app: &AppHandle, edit: impl FnOnce(&mut Config, &str), win: &WebviewWindow) {
    let id = app.state::<Docks>().get().screens.iter().find(|x| x.label == win.label() || x.bar == win.label()).map(|x| x.id.clone());
    let Some(id) = id else { return };
    let _ = update(app, |c| { edit(c, &id); Ok(()) });
}

/// Modifie les réglages, les enregistre et les applique. Un refus ne change rien.
pub fn update(app: &AppHandle, edit: impl FnOnce(&mut Config) -> Result<(), String>) -> Result<(), String> {
    let (saved, theme) = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        let mut next = s.cfg.clone();
        edit(&mut next)?;
        // Au moment de lier, chaque écran garde le dock qu'il avait : séparer le lui rendra.
        if next.lies && !s.cfg.lies { for x in &s.screens { next.keep(&x.id) } }
        s.cfg = next;
        (s.cfg.save(), s.cfg.theme)
    };
    if let Err(e) = saved { warn(format!("Réglage appliqué mais pas enregistré.\n{e}")) }
    if let Some(w) = app.get_webview_window(settings::LABEL) { let _ = w.set_theme(Some(settings::window_theme(theme))); }
    apply(app);
    refresh(app);
    Ok(())
}

/// Vrai une seule fois après chaque mise à jour, pour montrer les nouveautés.
pub fn first_run_of_version(app: &AppHandle) -> bool {
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let me = app.package_info().version.to_string();
    if s.cfg.vue == me { return false }
    s.cfg.vue = me;
    s.cfg.save().is_ok()
}

/// Suit les fenêtres ouvertes, les écrans et les barres que l'Explorateur ramènerait.
// ponytail: relecture toutes les 300 ms ; des crochets d'événements si le délai ou le coût gêne
pub fn watch_windows(app: AppHandle) {
    apps::com();
    let (mut peeked, mut off) = (false, 15);
    // À part : le son ou le réseau peuvent répondre lentement, et le dock ne doit pas attendre.
    let h = app.clone();
    std::thread::spawn(move || {
        apps::com();
        loop {
            if shell::is_active() { let now = status::read(); h.state::<Docks>().get().status = now }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
    loop {
        std::thread::sleep(Duration::from_millis(300));
        let mut again = glass::SCREENS_CHANGED.swap(false, Ordering::Relaxed);
        if shell::is_active() {
            let docks = app.state::<Docks>();
            // Fin de l'aperçu de la barre Windows : le dock reprend sa place.
            let peek = shell::peeking().is_some();
            if peeked && !peek { let h = app.clone(); let _ = app.run_on_main_thread(move || show(&h)); }
            peeked = peek;
            // Barres revenues : l'Explorateur a peut-être redémarré et oublié l'espace réservé.
            if shell::rehide() { docks.get().reserved.clear(); again = true }
            // Windows décale les fenêtres quand l'espace libre change : le dock revient à sa place.
            again |= docks.get().spots.values().any(|&(h, x, y)| apps::corner(h).is_some_and(|c| c != (x, y)));
        }
        if again {
            let h = app.clone();
            let _ = app.run_on_main_thread(move || apply(&h));
        }
        // Les cinq secondes après un retour à Windows.
        if !shell::is_active() { if off < 15 { off += 1; shell::reshow() } continue }
        off = 0;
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
