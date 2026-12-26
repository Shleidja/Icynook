#![windows_subsystem = "windows"]

mod apps;
mod config;
mod dock;
mod glass;
mod shell;

use std::{
    io::{self, BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    process::{ChildStdin, Command, Stdio},
    ptr,
    time::Duration,
};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, Wry,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
    System::{
        Console::{AttachConsole, ATTACH_PARENT_PROCESS},
        Threading::CreateMutexW,
    },
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_SETFOREGROUND},
};

struct Tick(CheckMenuItem<Wry>);

/// Message à l'écran, sans bloquer l'application.
pub fn warn(text: String) {
    std::thread::spawn(move || {
        let (t, c) = (shell::wide(&text), shell::wide("Mode Mac"));
        unsafe { MessageBoxW(ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) }
    });
}

/// À appeler sur le fil principal.
pub fn toggle(app: AppHandle) {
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
    dock::apply(app);
    if on { dock::refresh(app) }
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

fn run() {
    unsafe { CreateMutexW(ptr::null(), 0, shell::wide("Local\\ModeMac").as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return }
    // Une sauvegarde encore là : le PC s'est arrêté brutalement. On repart d'un Windows propre.
    let _ = shell::restore();
    tauri::Builder::default()
        .manage(dock::Docks::load())
        .invoke_handler(tauri::generate_handler![dock::pret, dock::place, dock::icone, dock::agir])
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
            if let Err(e) = start_guard(&h) {
                warn(format!("Le mode Mac ne s'est pas lancé, ton bureau n'a pas changé.\n{e}"));
                // Laisse le temps de lire : l'application s'arrête ensuite d'elle-même.
                std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(20)); h.exit(1) });
                return Ok(());
            }
            set_mode(&h, true);
            let h2 = h.clone();
            std::thread::spawn(move || dock::watch_windows(h2));
            std::thread::spawn(move || dock::watch_mouse(h));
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
