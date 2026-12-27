#![windows_subsystem = "windows"]

mod adopt;
mod apps;
mod bar;
mod config;
mod desktop;
mod dock;
mod glass;
mod settings;
mod shell;
mod status;
mod update;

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
    std::thread::spawn(move || message(&text));
}

/// Attend que le message soit fermé.
fn message(text: &str) {
    let (t, c) = (shell::wide(text), shell::wide("Icynook"));
    unsafe { MessageBoxW(ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) };
}

/// À appeler sur le fil principal.
pub fn toggle(app: AppHandle) {
    set_mode(&app, !shell::is_active());
}

/// Rend le bureau Windows, puis ferme l'application. Sur le fil principal.
pub fn quit(app: &AppHandle) {
    set_mode(app, false);
    app.exit(0);
}

/// Le seul endroit qui active ou désactive le mode. À appeler sur le fil principal.
fn set_mode(app: &AppHandle, on: bool) {
    if on != shell::is_active() { desktop::note() } // avant que la zone libre change
    let result = if on { shell::hide() } else { shell::restore() };
    if let Err(e) = result {
        // Une activation ratée ne laisse rien à moitié fait.
        if on { let _ = shell::restore(); }
        warn(if on { format!("Icynook n'a pas pu s'activer.\n{e}") } else { format!("La barre des tâches n'est pas entièrement revenue.\n{e}") });
    }
    let on = shell::is_active();
    dock::apply(app);
    if on { dock::refresh(app) } else { settings::push(app) }
    let _ = app.state::<Tick>().0.set_checked(on);
}

/// Lance le vrai gardien puis se termine : orphelin, le gardien survit quand on tue l'application
/// avec tous ses descendants, comme le fait un terminal qu'on ferme.
fn detach_guard(pid: &str) -> io::Result<()> {
    Command::new(std::env::current_exe()?).args(["--watch", pid]).creation_flags(0x0000_0008).spawn().map(drop)
}

/// Lance le gardien et attend qu'il soit prêt. Sans lui, pas de mode.
fn start_guard(app: &AppHandle) -> io::Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--guard", &std::process::id().to_string()])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(0x0000_0008) // DETACHED_PROCESS : il survit à la fermeture du terminal
        .spawn()?;
    let mut answer: ChildStdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    if !matches!(lines.next(), Some(Ok(l)) if l == "pret") {
        return Err(io::Error::other("Le raccourci Ctrl+Alt+Maj+M est déjà pris par une autre application."));
    }
    let _ = child.wait(); // l'intermédiaire, voir detach_guard
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in lines.map_while(Result::ok) {
            let (h, (tx, rx)) = (app.clone(), std::sync::mpsc::channel());
            let _ = app.run_on_main_thread(move || { toggle(h); let _ = tx.send(()); });
            // Fil principal figé : on ne répond pas, et le gardien prend la main.
            if rx.recv().is_ok() { let _ = writeln!(answer, "ok"); }
        }
        // Le gardien a disparu : on ne reste pas actif sans filet.
        let h = app.clone();
        let _ = app.run_on_main_thread(move || set_mode(&h, false));
        message("Le gardien s'est arrêté. Le bureau Windows est rétabli ; relance Icynook.");
        let h = app.clone();
        let _ = app.run_on_main_thread(move || quit(&h));
    });
    Ok(())
}

fn run() {
    unsafe { CreateMutexW(ptr::null(), 0, shell::wide(shell::APP).as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return shell::ask_open() }
    shell::wait_taskbar();
    desktop::wait_icons();
    // Une sauvegarde encore là : le PC s'est arrêté brutalement. On repart d'un Windows propre.
    let _ = shell::restore();
    tauri::Builder::default()
        .manage(dock::Docks::load())
        .invoke_handler(tauri::generate_handler![dock::pret, dock::place, dock::icone, dock::agir, bar::barre,
            settings::regler, settings::epingler, settings::regarder, settings::mode, settings::demarrage, update::maj, update::notes])
        .setup(|app| {
            let h = app.handle().clone();
            let tick = CheckMenuItem::with_id(app, "mode", "Icynook", true, false, Some("Ctrl+Alt+Shift+M"))?;
            let menu = Menu::with_items(app, &[&tick, &MenuItem::with_id(app, "settings", "Réglages", true, None::<&str>)?, &MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)?])?;
            app.manage(Tick(tick));
            TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Icynook").menu(&menu)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "mode" => toggle(app.clone()),
                    "settings" => settings::open(app.clone(), None, ""),
                    _ => quit(app),
                })
                .build(app)?;
            if let Err(e) = start_guard(&h) {
                warn(format!("Icynook ne s'est pas lancé, ton bureau n'a pas changé.\n{e}"));
                // Laisse le temps de lire : l'application s'arrête ensuite d'elle-même.
                std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(20)); h.exit(1) });
                return Ok(());
            }
            set_mode(&h, true);
            let h2 = h.clone();
            std::thread::spawn(move || dock::watch_windows(h2));
            let h3 = h.clone();
            std::thread::spawn(move || dock::watch_mouse(h3));
            settings::startup_as_wanted(&h);
            if dock::first_run_of_version(&h) { settings::open(h.clone(), None, "maj") }
            let h5 = h.clone();
            std::thread::spawn(move || desktop::watch(h5));
            let h4 = h.clone();
            std::thread::spawn(move || update::watch(h4));
            std::thread::spawn(move || shell::listen(
                || settings::open(h.clone(), None, ""),
                || { let q = h.clone(); let _ = h.run_on_main_thread(move || quit(&q)); },
            ));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("démarrage impossible");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if !args.is_empty() && !matches!(args[0], "--watch" | "--guard") { unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }; }
    let done = match args[..] {
        [] => return run(),
        ["--state"] => { println!("{}", shell::report()); Ok(()) }
        ["--restore"] => shell::restore_firmly(),
        ["--selftest"] => shell::selftest().map(|s| println!("{s}")),
        // Pour l'installateur, avant de remplacer ou de retirer l'application.
        ["--quit"] => shell::quit_running(),
        ["--uninstall"] => shell::quit_running().and_then(|_| settings::set_startup(false)),
        ["--adopt"] => adopt::adopt(),
        // Vérifie les règles sans toucher au bureau.
        ["--check"] => { shell::check_rules(); println!("règles vérifiées"); Ok(()) }
        // Diagnostic : la place de chaque icône du bureau.
        ["--icons"] => desktop::report().map(|s| println!("{s}")).map_err(io::Error::other),
        ["--guard", pid] => detach_guard(pid),
        ["--watch", pid] => pid.parse().map_err(io::Error::other).and_then(shell::watch),
        _ => Err(io::Error::other("options : --restore, --state, --check, --selftest, --quit, --uninstall")),
    };
    if let Err(e) = done { eprintln!("{e}"); std::process::exit(1) }
}
