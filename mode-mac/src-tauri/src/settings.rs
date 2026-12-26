//! La fenêtre des réglages, et le lancement au démarrage de Windows.
use crate::{apps, config::{self, Pin, Theme}, dock::{self, Docks, Item}, shell};
use serde_json::{json, Map, Value};
use std::{io, mem, ptr};
use tauri::{
    window::{Effect, EffectsBuilder},
    AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

pub const LABEL: &str = "reglages";
const SIZE: (f64, f64) = (780.0, 560.0);

/// Ouvre la fenêtre, ou la ramène devant. `from` : le dock ou la barre d'où vient le clic.
/// Sur un fil à part : créer une fenêtre pendant un clic bloquerait la page.
pub fn open(app: AppHandle, from: Option<String>) {
    std::thread::spawn(move || if let Err(e) = build(&app, from) { crate::warn(format!("Les réglages ne s'ouvrent pas.\n{e}")) });
}

fn build(app: &AppHandle, from: Option<String>) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window(LABEL) {
        w.unminimize()?;
        w.show()?;
        return w.set_focus();
    }
    let pins = apps::taskbar_pins();
    let (theme, spot) = {
        let docks = app.state::<Docks>();
        let mut s = docks.get();
        s.known = pins;
        let screen = s.screens.iter().find(|x| from.as_ref().is_some_and(|f| *f == x.label || *f == x.bar))
            .or_else(|| s.screens.iter().find(|x| (x.rect.0, x.rect.1) == (0, 0)));
        // Au milieu de l'écran où l'on a cliqué.
        let spot = screen.map(|x| {
            let mid = |start: i32, len: i32, size: f64| start + (len - (size * x.scale) as i32) / 2;
            PhysicalPosition::new(mid(x.rect.0, x.rect.2, SIZE.0), mid(x.rect.1, x.rect.3, SIZE.1))
        });
        (s.cfg.theme, spot)
    };
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("settings.html".into()))
        .title("Réglages du mode Mac").inner_size(SIZE.0, SIZE.1).min_inner_size(700.0, 480.0).visible(false)
        .transparent(true).effects(EffectsBuilder::new().effect(Effect::Acrylic).build())
        .theme(Some(window_theme(theme)))
        .disable_drag_drop_handler() // sinon la page ne peut pas déplacer les icônes
        .build()?;
    let h = app.clone();
    win.on_window_event(move |e| if let WindowEvent::Destroyed = e {
        {
            let docks = h.state::<Docks>();
            let mut s = docks.get();
            s.edited.clear();
            s.known.clear();
            s.sent.remove(LABEL);
            s.items.remove(LABEL);
        }
        dock::refresh(&h);
    });
    if let Some(p) = spot { win.set_position(p)? }
    win.show()?;
    win.set_focus()
}

pub fn window_theme(t: Theme) -> tauri::Theme {
    if t == Theme::Sombre { tauri::Theme::Dark } else { tauri::Theme::Light }
}

/// Tient la fenêtre à jour, si elle est ouverte.
pub fn push(app: &AppHandle) {
    let Some(win) = app.get_webview_window(LABEL) else { return };
    let json = {
        let docks = app.state::<Docks>();
        let mut guard = docks.get();
        let s = &mut *guard;
        // Ce qu'on peut garder dans un dock : ce qui y est déjà, la barre des tâches, et ce qui est ouvert.
        let open = s.items.iter().filter(|(k, _)| *k != LABEL).flat_map(|(_, l)| l).filter(|i| i.genre == "app")
            .map(|i| Pin { nom: i.nom.clone(), lancer: i.lancer.clone(), exe: i.cle.clone() });
        for p in s.cfg.ecrans.values().chain(Some(&s.cfg.commun)).flat_map(|d| d.epingles.clone()).chain(open) {
            if !s.known.iter().any(|k| k.exe == p.exe) { s.known.push(p) }
        }
        s.items.insert(LABEL.into(), s.known.iter().map(Item::from).collect());
        let screens: Vec<Value> = s.screens.iter().map(|x| {
            let main = if (x.rect.0, x.rect.1) == (0, 0) { ", écran principal" } else { "" };
            json!({ "id": x.id, "nom": x.name(), "detail": format!("{} × {}{main}", x.rect.2, x.rect.3) })
        }).collect();
        let docks: Map<String, Value> = s.screens.iter().map(|x| {
            let d = s.cfg.dock(&x.id);
            let mut v = json!(d);
            v["epingles"] = d.epingles.iter().map(|p| p.exe.as_str()).collect();
            (x.id.clone(), v)
        }).collect();
        let json = json!({
            "mode": shell::is_active(), "demarrage": at_startup(), "lies": s.cfg.lies, "toutes": s.cfg.toutes,
            "theme": s.cfg.theme, "verre_partout": s.cfg.verre_partout, "icones_bureau": s.cfg.icones_bureau,
            "ecrans": screens, "docks": docks, "candidats": s.items[LABEL],
        }).to_string();
        if s.sent.get(LABEL) == Some(&json) { return }
        s.sent.insert(LABEL.into(), json.clone());
        json
    };
    let _ = win.eval(format!("window.etat && etat({json})"));
}

fn known_screen(app: &AppHandle, id: &str) -> Result<(), String> {
    app.state::<Docks>().get().screens.iter().any(|x| x.id == id).then_some(()).ok_or_else(|| "écran inconnu".into())
}

/// Change des réglages : ceux d'un écran, ou ceux de toute l'application sans `ecran`.
#[tauri::command]
pub fn regler(app: AppHandle, ecran: Option<String>, valeurs: Map<String, Value>) -> Result<(), String> {
    if let Some(id) = &ecran { known_screen(&app, id)? }
    dock::update(&app, |c| {
        match &ecran {
            Some(id) => { let d = c.dock_mut(id); *d = config::patched(d, &valeurs)?; d.sane() }
            None => *c = config::patched(c, &valeurs)?,
        }
        Ok(())
    })
}

/// Les applications gardées dans un dock, dans l'ordre. La page ne choisit que parmi celles qu'on lui a données.
#[tauri::command]
pub fn epingler(app: AppHandle, ecran: String, cles: Vec<String>) -> Result<(), String> {
    known_screen(&app, &ecran)?;
    let known = app.state::<Docks>().get().known.clone();
    let pins = cles.iter().map(|c| known.iter().find(|p| p.exe == *c).cloned()).collect::<Option<Vec<_>>>().ok_or("application inconnue")?;
    dock::update(&app, |c| { c.dock_mut(&ecran).epingles = pins; Ok(()) })
}

/// Entoure les docks qu'on est en train de régler.
#[tauri::command]
pub fn regarder(app: AppHandle, ecrans: Vec<String>) {
    app.state::<Docks>().get().edited = ecrans;
    dock::refresh(&app);
}

#[tauri::command]
pub fn mode(app: AppHandle) { crate::toggle(app) }

#[tauri::command]
pub fn demarrage(app: AppHandle, oui: bool) -> Result<(), String> {
    set_startup(oui).map_err(|e| e.to_string())?;
    push(&app);
    Ok(())
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Où le Gestionnaire des tâches note qu'il a désactivé une application au démarrage.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const NAME: &str = "ModeMac";

fn command() -> io::Result<String> { Ok(format!("\"{}\"", std::env::current_exe()?.display())) }

fn read(key: &str, kind: u32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; 2048];
    let mut len = buf.len() as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, shell::wide(key).as_ptr(), shell::wide(NAME).as_ptr(), kind, ptr::null_mut(), buf.as_mut_ptr() as _, &mut len) };
    buf.truncate(len as usize);
    (r == 0).then_some(buf)
}

/// Vrai si Windows lancera bien cette copie-ci de l'application.
fn at_startup() -> bool {
    let bytes = |s: String| shell::wide(&s).into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let blocked = read(APPROVED, RRF_RT_REG_BINARY).is_some_and(|v| v.first().is_some_and(|b| b & 1 == 1));
    !blocked && command().is_ok_and(|c| read(RUN, RRF_RT_REG_SZ) == Some(bytes(c)))
}

pub fn set_startup(on: bool) -> io::Result<()> {
    let name = shell::wide(NAME);
    let delete = |key: &str| unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, shell::wide(key).as_ptr(), name.as_ptr()) };
    delete(APPROVED); // absent la plupart du temps
    let r = if on {
        let c = shell::wide(&command()?);
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, shell::wide(RUN).as_ptr(), name.as_ptr(), REG_SZ, c.as_ptr() as _, mem::size_of_val(&c[..]) as u32) }
    } else {
        delete(RUN)
    };
    if r == 0 || (!on && r == 2) { Ok(()) } else { Err(io::Error::from_raw_os_error(r as i32)) }
}
