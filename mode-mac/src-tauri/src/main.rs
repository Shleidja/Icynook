#![windows_subsystem = "windows"]

mod glass;
mod shell;

use std::{
    collections::HashMap,
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{ChildStdin, Command, Stdio},
    ptr,
    sync::Mutex,
    time::Duration,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, POINT},
    System::{
        Console::{AttachConsole, ATTACH_PARENT_PROCESS},
        Threading::CreateMutexW,
    },
    UI::WindowsAndMessaging::{GetCursorPos, MessageBoxW, MB_ICONWARNING, MB_SETFOREGROUND},
};

/// Rectangle de chaque dock à l'écran, pour savoir où les clics comptent.
struct Docks(Mutex<HashMap<String, (i32, i32, i32, i32)>>);
struct Tick(CheckMenuItem<Wry>);

const BAND: u32 = 180; // hauteur de la fenêtre des icônes : dock + place pour la loupe et l'étiquette

/// Message à l'écran, sans bloquer l'application.
fn warn(text: String) {
    std::thread::spawn(move || {
        let (t, c) = (shell::wide(&text), shell::wide("Mode Mac"));
        unsafe { MessageBoxW(ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) }
    });
}

/// La page donne le rectangle du dock, en pixels physiques dans sa fenêtre.
#[tauri::command]
fn place(win: WebviewWindow, docks: tauri::State<Docks>, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    let o = win.outer_position().map_err(|e| e.to_string())?;
    let icons = win.hwnd().map_err(|e| e.to_string())?.0 as isize;
    let (label, gx, gy) = (win.label().to_owned(), o.x + x, o.y + y);
    docks.0.lock().unwrap().insert(label.clone(), (gx, gy, w, h));
    win.run_on_main_thread(move || {
        if let Err(e) = glass::place(&label, icons, gx, gy, w, h) { eprintln!("verre : {e}") }
    }).map_err(|e| e.to_string())
}

/// Sur le fil principal, comme toute commande synchrone de Tauri.
#[tauri::command]
fn toggle(app: AppHandle) {
    set_mode(&app, !shell::is_active());
}

/// Le seul endroit qui active ou désactive le mode. À appeler sur le fil principal.
fn set_mode(app: &AppHandle, on: bool) {
    let result = if on { shell::hide() } else { shell::restore() };
    if let Err(e) = result {
        // Une activation ratée ne laisse rien à moitié fait.
        if on { let _ = shell::restore(); }
        warn(if on { format!("Le mode Mac n'a pas pu s'activer.\n{e}") } else { format!("La barre des tâches n'est pas entièrement revenue.\n{e}") });
    }
    let on = shell::is_active();
    for (_, w) in app.webview_windows() { let _ = if on { w.show() } else { w.hide() }; }
    glass::show(on);
    let _ = app.state::<Tick>().0.set_checked(on);
}

/// Lance le gardien et attend qu'il soit prêt. Sans lui, pas de mode Mac.
fn start_guard(app: &AppHandle) -> io::Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--watch", &std::process::id().to_string()])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(0x0000_0008) // DETACHED_PROCESS : il survit à la fermeture du terminal
        .spawn()?;
    let mut answer: ChildStdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    if !matches!(lines.next(), Some(Ok(l)) if l == "pret") {
        return Err(io::Error::other("Le raccourci Ctrl+Alt+Maj+M est déjà pris par une autre application."));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in lines.map_while(Result::ok) {
            let (h, (tx, rx)) = (app.clone(), std::sync::mpsc::channel());
            let _ = app.run_on_main_thread(move || { toggle(h); let _ = tx.send(()); });
            // Fil principal figé : on ne répond pas, et le gardien prend la main.
            if rx.recv().is_ok() { let _ = writeln!(answer, "ok"); }
        }
        // Le gardien a disparu : on ne reste pas en mode Mac sans filet.
        let h = app.clone();
        let _ = app.run_on_main_thread(move || {
            set_mode(&h, false);
            warn("Le gardien s'est arrêté. Le bureau Windows est rétabli ; relance Mode Mac.".into());
            h.exit(1);
        });
    });
    Ok(())
}

fn build_docks(app: &tauri::App) -> tauri::Result<()> {
    // Un dock par écran. Les écrans viennent de Windows, jamais codés en dur.
    for (i, m) in app.available_monitors()?.iter().enumerate() {
        let label = format!("dock{i}");
        let (pos, size) = (m.position(), m.size());
        let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("dock.html".into()))
            .title("Mode Mac").decorations(false).transparent(true).shadow(false)
            .always_on_top(true).skip_taskbar(true).focused(false).focusable(false).resizable(false).visible(false)
            .build()?;
        win.set_size(PhysicalSize::new(size.width, BAND))?;
        win.set_position(PhysicalPosition::new(pos.x, pos.y + size.height as i32 - BAND as i32))?;
        win.set_ignore_cursor_events(true)?;
        // Sans verre, le dock reste utilisable : on le signale et on continue.
        if let Err(e) = glass::create(&label, 0.3, 20.0 * m.scale_factor() as f32) { eprintln!("verre : {e}") }
    }
    Ok(())
}

/// Hors du dock, la fenêtre transparente laisse passer les clics. Au passage,
/// on vérifie que l'Explorateur n'a pas ramené ses barres : il le fait souvent
/// juste après l'activation. Vérifier plus souvent coûte sans rien accélérer (mesuré).
// ponytail: sondage toutes les 15 ms ; un crochet souris si la mesure montre un coût
fn follow_mouse(h: AppHandle) {
    let mut over: HashMap<String, bool> = HashMap::new();
    for tick in 0u64.. {
        std::thread::sleep(Duration::from_millis(if shell::is_active() { 15 } else { 100 }));
        if !shell::is_active() { continue }
        if tick % 20 == 0 { shell::rehide() }
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } == 0 { continue }
        let rects: Vec<_> = h.state::<Docks>().0.lock().unwrap().iter().map(|(k, r)| (k.clone(), *r)).collect();
        for (label, (x, y, w, hh)) in rects {
            let inside = p.x >= x && p.x < x + w && p.y >= y && p.y < y + hh;
            if over.insert(label.clone(), inside) != Some(inside) {
                if let Some(win) = h.get_webview_window(&label) { let _ = win.set_ignore_cursor_events(!inside); }
            }
        }
    }
}

fn run() {
    unsafe { CreateMutexW(ptr::null(), 0, shell::wide("Local\\ModeMac").as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return }
    // Une sauvegarde encore là : le PC s'est arrêté brutalement. On repart d'un Windows propre.
    let _ = shell::restore();
    tauri::Builder::default()
        .manage(Docks(Mutex::default()))
        .invoke_handler(tauri::generate_handler![place, toggle])
        .setup(|app| {
            let h = app.handle().clone();
            let tick = CheckMenuItem::with_id(app, "mode", "Mode Mac", true, false, Some("Ctrl+Alt+Shift+M"))?;
            let menu = Menu::with_items(app, &[&tick, &MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?])?;
            app.manage(Tick(tick));
            TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Mode Mac").menu(&menu)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "mode" => toggle(app.clone()),
                    _ => { set_mode(app, false); app.exit(0) }
                })
                .build(app)?;
            build_docks(app)?;
            if let Err(e) = start_guard(&h) {
                warn(format!("Le mode Mac ne s'est pas lancé, ton bureau n'a pas changé.\n{e}"));
                // Laisse le temps de lire : l'application s'arrête ensuite d'elle-même.
                std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(20)); h.exit(1) });
                return Ok(());
            }
            set_mode(&h, true);
            std::thread::spawn(move || follow_mouse(h));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("démarrage impossible");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !args.is_empty() && args[0] != "--watch" { unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }; }
    let done = match args[..] {
        [] => return run(),
        ["--state"] => { println!("{}", shell::report()); Ok(()) }
        ["--restore"] => shell::restore(),
        ["--selftest"] => shell::selftest().map(|s| println!("{s}")),
        ["--watch", pid] => pid.parse().map_err(io::Error::other).and_then(shell::watch),
        _ => Err(io::Error::other("options : --restore, --state, --selftest")),
    };
    if let Err(e) = done { eprintln!("{e}"); std::process::exit(1) }
}
