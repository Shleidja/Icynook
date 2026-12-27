#![windows_subsystem = "windows"]

mod adopt;
mod apps;
mod config;
mod desktop;
mod dock;
mod i18n;
mod panels;
mod settings;
mod shell;
mod update;

use dock::{bar, previews};
use panels::{audio, display, launcher, music, network, notices, weather};
use shell::tray;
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

/// For every window, or WebView2 refuses to open the next one. `process-per-site`: all the pages are drawn by one
/// process instead of one per window. The rest is what Tauri passes on its own, which this replaces.
pub const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --process-per-site";

/// Message on screen, without blocking the application.
pub fn warn(text: String) {
    std::thread::spawn(move || message(&text));
}

/// Waits for the message to be closed.
fn message(text: &str) {
    let (t, c) = (shell::wide(text), shell::wide("Icynook"));
    unsafe { MessageBoxW(ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) };
}

/// Call on the main thread.
pub fn toggle(app: AppHandle) {
    set_mode(&app, !shell::is_active());
}

/// Gives the Windows desktop back, then quits. On the main thread.
pub fn quit(app: &AppHandle) {
    set_mode(app, false);
    app.exit(0);
}

/// The only place that turns the mode on or off. Call on the main thread.
fn set_mode(app: &AppHandle, on: bool) {
    if on != shell::is_active() { desktop::note() } // before the work area changes
    let result = if on { shell::hide() } else { shell::restore() };
    if let Err(e) = result {
        // A failed activation leaves nothing half done.
        if on { let _ = shell::restore(); }
        warn(if on { format!("{}\n{e}", i18n::t("Icynook could not turn on.")) } else { format!("{}\n{e}", i18n::t("The taskbar did not come back entirely.")) });
    }
    let on = shell::is_active();
    dock::apply(app);
    if on { dock::refresh(app) } else { settings::push(app) }
    let _ = app.state::<Tick>().0.set_checked(on);
}

/// Starts the real guard then exits: orphaned, the guard survives when the application is killed
/// with all its descendants, as a closing terminal does.
fn detach_guard(pid: &str, key: &str) -> io::Result<()> {
    Command::new(std::env::current_exe()?).args(["--watch", pid, key]).creation_flags(0x0000_0008).spawn().map(drop)
}

/// Starts the guard and waits for it to be ready. No guard, no mode.
fn start_guard(app: &AppHandle) -> io::Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .args(["--guard", &std::process::id().to_string(), &app.state::<dock::Docks>().get().cfg.emergency_key.to_string()])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .creation_flags(0x0000_0008) // DETACHED_PROCESS: survives the closing of the terminal
        .spawn()?;
    let mut answer: ChildStdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let ready = lines.next().and_then(Result::ok).and_then(|l| l.strip_prefix("ready ")?.chars().next());
    if let Some(key) = ready { let _ = shell::EMERGENCY.set(key); } else {
        return Err(io::Error::other(i18n::t("The shortcut Ctrl+Alt+Shift+M is already taken by another application.")));
    }
    let _ = child.wait(); // the go-between, see detach_guard
    let app = app.clone();
    std::thread::spawn(move || {
        for _ in lines.map_while(Result::ok) {
            let (h, (tx, rx)) = (app.clone(), std::sync::mpsc::channel());
            let _ = app.run_on_main_thread(move || { toggle(h); let _ = tx.send(()); });
            // Main thread frozen: do not answer, and the guard takes over.
            if rx.recv().is_ok() { let _ = writeln!(answer, "ok"); }
        }
        // The guard is gone: do not stay active without a safety net.
        let h = app.clone();
        let _ = app.run_on_main_thread(move || set_mode(&h, false));
        message(&i18n::t("The guard stopped. The Windows desktop is back; start Icynook again."));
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
    // A snapshot still there: the computer stopped abruptly. Start again from a clean Windows.
    let _ = shell::restore();
    tauri::Builder::default()
        // Otherwise Windows stops telling us about the Windows key as soon as one of our windows has the keyboard.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .manage(dock::Docks::load())
        .invoke_handler(tauri::generate_handler![dock::refresh::ready, dock::actions::place, dock::actions::icon, dock::actions::badge_picture, dock::actions::act, dock::actions::dock_shown, dock::actions::reorder, dock::actions::summon, settings::set_layout, bar::bar_action,
            audio::sound, audio::set_sound, audio::use_output, launcher::start, launcher::pin_start, launcher::set_start, launcher::find_files, launcher::open_link, launcher::power, launcher::keyboard,
            network::net, network::set_radio, network::connect, network::disconnect, display::display, display::set_brightness, notices::date, notices::clear_notices, weather::set_city,
            previews::views, previews::view_action, previews::shots,
            music::music, music::cover, music::music_action,
            settings::set_options, settings::set_pins, settings::take_pins, settings::highlight, settings::set_folders, settings::add_folder, settings::set_icy,
            settings::toggle_mode, settings::set_startup, update::update, update::release_notes])
        .setup(|app| {
            let h = app.handle().clone();
            i18n::choose(app.state::<dock::Docks>().get().cfg.language);
            let tick = CheckMenuItem::with_id(app, "mode", "Icynook", true, false, None::<&str>)?;
            let menu = Menu::with_items(app, &[&tick, &MenuItem::with_id(app, "settings", i18n::t("Settings"), true, None::<&str>)?, &MenuItem::with_id(app, "quit", i18n::t("Quit"), true, None::<&str>)?])?;
            app.manage(Tick(tick));
            TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).tooltip("Icynook").menu(&menu)
                .on_menu_event(|app, e| match e.id().as_ref() {
                    "mode" => toggle(app.clone()),
                    "settings" => settings::open(app.clone(), None, ""),
                    _ => quit(app),
                })
                .build(app)?;
            let started = start_guard(&h);
            // Known once the guard is up.
            let _ = app.state::<Tick>().0.set_accelerator(Some(shell::emergency()));
            if let Err(e) = started {
                warn(format!("{}\n{e}", i18n::t("Icynook did not start, your desktop has not changed.")));
                // Leaves time to read: the application then stops by itself.
                std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(20)); h.exit(1) });
                return Ok(());
            }
            set_mode(&h, true);
            let h2 = h.clone();
            std::thread::spawn(move || dock::watch_windows(h2));
            let h3 = h.clone();
            std::thread::spawn(move || dock::watch_mouse(h3));
            settings::startup_as_wanted(&h);
            if !app.state::<dock::Docks>().get().cfg.welcomed { settings::open(h.clone(), None, "welcome") }
            else if dock::first_run_of_version(&h) { settings::open(h.clone(), None, "updates") }
            let h6 = h.clone();
            std::thread::spawn(move || launcher::watch_keys(h6));
            std::thread::spawn(|| { apps::com(); let _ = launcher::all_apps(); });
            std::thread::spawn(tray::listen);
            let h7 = h.clone();
            std::thread::spawn(move || weather::watch(h7));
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
        .expect("startup failed");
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
        // For the installer, before replacing or removing the application.
        ["--quit"] => shell::quit_running(),
        ["--uninstall"] => shell::quit_running().and_then(|_| settings::write_startup(false)),
        ["--adopt"] => adopt::adopt(),
        // Checks the rules without touching the desktop.
        ["--check"] => { shell::check_rules(); println!("rules checked"); Ok(()) }
        ["--verify", setup] => update::verify_file(setup),
        // Diagnostic: the place of every desktop icon.
        ["--icons"] => desktop::report().map(|s| println!("{s}")).map_err(io::Error::other),
        ["--guard", pid, key] => detach_guard(pid, key),
        ["--watch", pid, key] => pid.parse().map_err(io::Error::other).and_then(|pid| shell::watch(pid, key.chars().next().unwrap_or('M'))),
        _ => Err(io::Error::other("options: --restore, --state, --check, --selftest, --quit, --uninstall")),
    };
    if let Err(e) = done { eprintln!("{e}"); std::process::exit(1) }
}
