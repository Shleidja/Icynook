//! Hide the taskbar and, above all, give it back.
pub mod overlay;
pub mod taskbar;
pub mod tray;

use std::{
    fs,
    io::{self, BufRead, Write},
    mem,
    path::{Path, PathBuf},
    ptr,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT, WAIT_OBJECT_0},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONULL},
    System::Threading::{
        CreateEventW, CreateMutexW, OpenEventW, OpenMutexW, OpenProcess, SetEvent, TerminateProcess, WaitForMultipleObjects,
        WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    },
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, SendInput, INPUT, INPUT_KEYBOARD, KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL,
            MOD_NOREPEAT, MOD_SHIFT,
        },
        Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA},
        WindowsAndMessaging::*,
    },
};

/// Is the mode on? The lock keeps a taskbar from being hidden again while it is being given back.
static ACTIVE: Mutex<bool> = Mutex::new(false);

fn active() -> std::sync::MutexGuard<'static, bool> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_active() -> bool {
    *active()
}

/// %APPDATA%\Icynook, created if needed.
/// Runs `f` if Icynook stands in for the taskbar. Never waits: the thread of our taskbar must keep answering
/// while the mode changes.
pub fn while_active(f: impl FnOnce()) {
    if let Ok(on) = ACTIVE.try_lock() { if *on { f() } }
}

pub fn data_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA not found"))?;
    let dir = PathBuf::from(base).join("Icynook");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Never a half-written file: write next to it, then replace.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

fn snapshot_path() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("snapshot.json"))
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The main taskbar and the one of each secondary screen.
pub fn taskbars() -> Vec<HWND> {
    let mut found = vec![];
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let class = wide(class);
        let mut h: HWND = ptr::null_mut();
        loop {
            h = unsafe { FindWindowExW(ptr::null_mut(), h, class.as_ptr(), ptr::null()) };
            if h.is_null() { break }
            let mut title = [0; 16];
            let n = unsafe { GetWindowTextW(h, title.as_mut_ptr(), 16) } as usize;
            if String::from_utf16_lossy(&title[..n]) != tray::TITLE { found.push(h) }
        }
    }
    found
}

fn visible(h: HWND) -> bool {
    unsafe { IsWindowVisible(h) != 0 }
}

fn state() -> u32 {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 }
}

fn set_state(v: u32) {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    d.lParam = v as LPARAM;
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}

/// The desktop icon list. The wallpaper, Windows or Wallpaper Engine, is another window.
fn desk_icons() -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> i32 {
        unsafe {
            let view = FindWindowExW(h, ptr::null_mut(), wide("SHELLDLL_DefView").as_ptr(), ptr::null());
            if view.is_null() { return 1 }
            *(found as *mut HWND) = FindWindowExW(view, ptr::null_mut(), wide("SysListView32").as_ptr(), ptr::null());
            0
        }
    }
    let mut found: HWND = ptr::null_mut();
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
    (!found.is_null()).then_some(found)
}

/// Are the icons shown? IsWindowVisible also depends on parent windows: read the style.
fn desk_shown() -> bool {
    desk_icons().is_some_and(|h| unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_VISIBLE != 0)
}

/// Hides or shows the desktop icons, only while the mode is on. Icons already hidden in Windows stay hidden.
pub fn show_desk(on: bool) {
    let mode = active();
    if !*mode || on == desk_shown() { return }
    if on && !snapshot_path().and_then(fs::read).is_ok_and(|b| parse(&b).1) { return }
    if let Some(h) = desk_icons() { unsafe { ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE }) }; }
}

pub fn report() -> String {
    let bars: Vec<_> = taskbars().into_iter().map(visible).collect();
    let saved = snapshot_path().is_ok_and(|p| p.exists());
    format!("state={} visible={bars:?} snapshot={saved} icons={}", state(), desk_shown())
}

/// Snapshot first. Without a written snapshot, nothing is touched.
pub fn hide() -> io::Result<()> {
    let mut on = active();
    if taskbars().is_empty() { return Err(io::Error::other("taskbar not found")) }
    let path = snapshot_path()?;
    // A snapshot already there comes from a crash: it holds the genuine original state.
    if !path.exists() {
        write_atomic(&path, serde_json::json!({ "taskbar_state": state(), "icons": desk_shown() }).to_string().as_bytes())?;
    }
    set_state(ABS_AUTOHIDE);
    for h in taskbars() { unsafe { ShowWindow(h, SW_HIDE) }; }
    *on = true;
    // Explorer answers the change of state by showing its taskbars again for a few seconds: be quicker than the eye.
    std::thread::spawn(|| for _ in 0..400 { std::thread::sleep(Duration::from_millis(8)); rehide(); });
    Ok(())
}

/// Explorer recreates its taskbars when it restarts or a screen arrives: hide them again.
/// Returns true if that was needed.
pub fn rehide() -> bool {
    let on = active();
    if !*on { return false }
    let shown = peeking();
    let back: Vec<HWND> = taskbars().into_iter().filter(|&h| visible(h) && Some(h) != shown).collect();
    // Asynchronous: a frozen Explorer must not block us.
    for &h in &back { unsafe { ShowWindowAsync(h, SW_HIDE) }; }
    !back.is_empty()
}

/// While set, the main taskbar is given back for its notification icons.
static PEEK: Mutex<Option<Instant>> = Mutex::new(None);

pub fn main_bar() -> Option<HWND> { taskbars().first().copied() }

/// Shows the main taskbar for five seconds, longer while the mouse is over it.
/// Returns its window: focusing it slides it out of the screen edge.
pub fn peek() -> Option<HWND> {
    if !*active() { return None }
    let h = main_bar()?;
    *PEEK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(5));
    unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
    Some(h)
}

/// The taskbar being shown right now, if any.
pub fn peeking() -> Option<HWND> {
    let mut until = PEEK.lock().unwrap_or_else(|e| e.into_inner());
    let (end, h) = ((*until)?, main_bar()?);
    let (mut p, mut r) = (POINT { x: 0, y: 0 }, unsafe { mem::zeroed::<RECT>() });
    let over = unsafe { GetCursorPos(&mut p) != 0 && GetWindowRect(h, &mut r) != 0 }
        && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
    if over || Instant::now() < end { return Some(h) }
    *until = None;
    // Hidden here: this is not Explorer bringing it back by surprise.
    unsafe { ShowWindow(h, SW_HIDE) };
    None
}

/// Signs the keys we send, so that our own listening leaves them alone.
pub const OURS: usize = 0x1C7;

/// Presses a keyboard shortcut, such as Win+A, then releases everything.
pub fn press(keys: &[u16]) {
    let key = |vk: u16, up: bool| {
        let mut i: INPUT = unsafe { mem::zeroed() };
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki.wVk = vk;
        i.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
        i.Anonymous.ki.dwExtraInfo = OURS;
        i
    };
    let all: Vec<INPUT> = keys.iter().map(|&k| key(k, false)).chain(keys.iter().rev().map(|&k| key(k, true))).collect();
    unsafe { SendInput(all.len() as u32, all.as_ptr(), mem::size_of::<INPUT>() as i32) };
}

/// Mode off: completes a restoration Explorer interfered with, for instance by sliding a taskbar
/// away right after. Does nothing if everything is already in place.
pub fn reshow() {
    let on = active();
    if !*on { let _ = put_back(); }
}

/// Taskbar state, and whether desktop icons are shown.
/// Damaged file: taskbar always visible and icons shown, the Windows defaults.
fn parse(saved: &[u8]) -> (u32, bool) {
    let v: serde_json::Value = serde_json::from_slice(saved).unwrap_or_default();
    (v["taskbar_state"].as_u64().unwrap_or(0) as u32, v["icons"].as_bool().unwrap_or(true))
}

/// Makes the taskbars visible in any case, then puts the saved state back if there is one.
/// No effect if everything is already in place: safe to call several times.
pub fn restore() -> io::Result<()> {
    let mut on = active();
    *on = false;
    *PEEK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    put_back()
}

/// Called with the ACTIVE lock held, so as not to cross an activation.
fn put_back() -> io::Result<()> {
    crate::shell::overlay::give_back();
    for h in taskbars() { if !visible(h) { unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) }; } }
    let path = snapshot_path()?;
    if !path.exists() { return Ok(()) }
    let (saved, icons) = parse(&fs::read(&path).unwrap_or_default());
    if icons && !desk_shown() { if let Some(h) = desk_icons() { unsafe { ShowWindow(h, SW_SHOWNA) }; } }
    set_state(saved);
    // The snapshot only goes away once Windows confirms: otherwise we can try again.
    if state() != saved || !taskbars().into_iter().all(visible) || (icons && !desk_shown()) {
        return Err(io::Error::other(format!("incomplete restoration: {}", report())));
    }
    fs::remove_file(path)
}

/// The part of the screen of `band` where windows may maximise: left, top, right, bottom.
pub fn work_area(band: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let r = RECT { left: band.0, top: band.1, right: band.2, bottom: band.3 };
    let mut i: MONITORINFO = unsafe { mem::zeroed() };
    i.cbSize = mem::size_of::<MONITORINFO>() as u32;
    let found = unsafe { GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONULL), &mut i) != 0 };
    found.then_some((i.rcWork.left, i.rcWork.top, i.rcWork.right, i.rcWork.bottom))
}

/// Reserves a band along the screen edge: maximised windows stop before the dock.
/// `edge`: one of ABE_*. Calling again with another band moves it.
pub fn reserve(owner: HWND, edge: u32, band: RECT) {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    d.hWnd = owner;
    d.uCallbackMessage = WM_APP + 1;
    tray::aside(|| unsafe {
        SHAppBarMessage(ABM_NEW, &mut d); // refused if already registered, harmless
        d.uEdge = edge;
        d.rc = band;
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        d.rc = band; // the taskbar is hidden: keep the screen edge
        SHAppBarMessage(ABM_SETPOS, &mut d);
    });
}

pub fn release(owner: HWND) {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    d.hWnd = owner;
    tray::aside(|| unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) });
}

/// The letter the guard of this run listens to, which may not be the one chosen since.
pub static EMERGENCY: std::sync::OnceLock<char> = std::sync::OnceLock::new();

pub fn emergency() -> String { format!("Ctrl+Alt+Shift+{}", EMERGENCY.get().unwrap_or(&'M')) }

/// Guard process. It listens to Ctrl+Alt+Shift and a letter, and watches the application:
/// - shortcut: asks for the toggle; without an answer within 2 s, kills the application and restores;
/// - application gone, whatever the reason: restores.
pub fn watch(pid: u32, wanted: char) -> io::Result<()> {
    unsafe {
        CreateMutexW(ptr::null(), 0, wide(GUARD).as_ptr()); // held until the guard ends, see quit_running
        let app = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
        if app.is_null() { return restore() }
        // Another application may hold the chosen one: the usual one then, rather than no start at all.
        let take = |key: char| RegisterHotKey(ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, key as u32) != 0;
        let Some(key) = [wanted, 'M'].into_iter().find(|&k| take(k)) else { return Err(io::Error::other("shortcut already taken")) };
        let say = |s: &str| { let mut o = io::stdout(); let _ = writeln!(o, "{s}").and_then(|_| o.flush()); };
        let (tx, answers) = mpsc::channel();
        std::thread::spawn(move || for l in io::stdin().lock().lines().map_while(Result::ok) { if tx.send(l).is_err() { break } });
        say(&format!("ready {key}"));
        'wait: loop {
            if MsgWaitForMultipleObjects(1, &app, 0, INFINITE, QS_ALLINPUT) == WAIT_OBJECT_0 { break }
            let mut m: MSG = mem::zeroed();
            while PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message != WM_HOTKEY { continue }
                while answers.try_recv().is_ok() {} // a late answer does not count
                say("toggle");
                if answers.recv_timeout(Duration::from_secs(2)).is_err() {
                    TerminateProcess(app, 1);
                    WaitForSingleObject(app, 5000);
                    break 'wait;
                }
            }
        }
        UnregisterHotKey(ptr::null_mut(), 1); // free for an Icynook started again right away
        CloseHandle(app);
    }
    restore_firmly()
}

/// Names by which copies of Icynook recognise and talk to each other.
pub const APP: &str = "Local\\Icynook";
const GUARD: &str = "Local\\IcynookGuard";
const QUIT: &str = "Local\\IcynookQuit";
const OPEN: &str = "Local\\IcynookOpen";

fn running(name: &str) -> bool {
    let h = unsafe { OpenMutexW(PROCESS_SYNCHRONIZE, 0, wide(name).as_ptr()) };
    if !h.is_null() { unsafe { CloseHandle(h) }; }
    !h.is_null()
}

/// Waits for requests from other copies: open the settings, or quit. On its own thread.
pub fn listen(open: impl Fn(), quit: impl Fn()) {
    let events = [QUIT, OPEN].map(|n| unsafe { CreateEventW(ptr::null(), 0, 0, wide(n).as_ptr()) });
    if events.iter().any(|e| e.is_null()) { return }
    loop {
        match unsafe { WaitForMultipleObjects(2, events.as_ptr(), 0, INFINITE) } {
            0 => return quit(),
            1 => open(),
            _ => return,
        }
    }
}

fn ask(name: &str) -> bool {
    let e = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr()) };
    if e.is_null() { return false }
    unsafe { SetEvent(e); CloseHandle(e) };
    true
}

/// A second copy being launched asks the first one to open its settings.
pub fn ask_open() {
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    ask(OPEN);
}

/// For the installer: closes Icynook and its guard, and only returns once the desktop is restored.
pub fn quit_running() -> io::Result<()> {
    let gone = |seconds: u32, names: &[&str]| (0..seconds * 4).any(|_| {
        if !names.iter().any(|n| running(n)) { return true }
        std::thread::sleep(Duration::from_millis(250));
        false
    });
    // Just started, it may not be listening yet.
    let asked = || (0..20).any(|_| ask(QUIT) || { std::thread::sleep(Duration::from_millis(250)); false });
    if running(APP) && !(asked() && gone(5, &[APP])) {
        // Frozen: kill it, and its guard gives the desktop back.
        let glass = unsafe { FindWindowW(wide("IcynookGlass").as_ptr(), ptr::null()) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(glass, &mut pid) };
        let p = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if !p.is_null() { unsafe { TerminateProcess(p, 1); CloseHandle(p) }; }
    }
    if !gone(15, &[APP, GUARD]) { return Err(io::Error::other("Icynook does not quit")) }
    restore()
}

/// At sign-in, Icynook may start before the taskbar exists.
pub fn wait_taskbar() {
    for _ in 0..60 {
        if !taskbars().is_empty() { return }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Restores and insists for five seconds: Explorer may be busy, or still be sliding away
/// a taskbar we just gave back. Stops if Icynook was started again meanwhile.
pub fn restore_firmly() -> io::Result<()> {
    let mut last = restore();
    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(500));
        if running(APP) { break }
        last = restore();
    }
    last
}

pub fn check_rules() {
    crate::update::check_rules();
    crate::adopt::check_rules();
    crate::apps::check_rules();
    crate::shell::taskbar::check_rules();
    crate::shell::overlay::check_rules();
    crate::apps::check_copies().expect("the copies of the shortcuts");
    crate::dock::previews::check_rules();
    tray::check_rules();
    crate::desktop::check_rules();
    crate::i18n::check_rules();
    crate::config::check_rules();
    crate::dock::check_rules();
    crate::panels::launcher::check_rules();
    crate::panels::display::check_rules();
    crate::panels::weather::check_rules();
    crate::panels::wifi::check_rules();
    use crate::apps::same_app;
    assert!(same_app(r"C:\Users\x\AppData\Local\Discord\Discord.exe", r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe"));
    assert!(same_app(r"C:\Windows\explorer.exe", r"C:\WINDOWS\Explorer.EXE"));
    assert!(!same_app(r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe"));
    assert!(!same_app(r"C:\Program Files\tool.exe", r"C:\Program Files\Other\other.exe"));
    assert!(!same_app(r"C:\Program Files\Steam\steam.exe", r"C:\Program Files\Steam\steamapps\common\Game\game.exe"));
    assert_eq!(crate::apps::stable_exe(r"C:\P\Steam\bin\cef\cef.win64\steamwebhelper.exe"), r"C:\P\Steam\steam.exe");
    assert!(!same_app("", r"C:\a\b\c.exe"));
    assert!(same_app(r"C:\Program Files\LibreOffice\program\swriter.exe", r"C:\Program Files\LibreOffice\program\soffice.bin"));
    for (pin, exe) in [("blender-launcher", "blender"), ("UbisoftConnect", "upc"), ("EALauncher", "EADesktop"), ("LauncherPatcher", "Launcher"), ("launcher", "opera")] {
        assert!(same_app(&format!(r"C:\P\x\{pin}.exe"), &format!(r"C:\P\x\{exe}.exe")), "{pin}");
    }
    assert!(same_app(r"C:\P\Battle.net\Battle.net Launcher.exe", r"C:\P\Battle.net\Battle.net.exe"));
    assert!(!same_app(r"C:\Users\a\Downloads\tool.exe", r"C:\Users\a\Downloads\x\other.exe"));
    assert!(!same_app(r"C:\Users\a\Work\notes.txt", r"C:\Users\a\Work\dev\app.exe")); // a pinned document has no window of its own
}

/// Ten toggles: the final state must be the initial one.
pub fn selftest() -> io::Result<String> {
    assert_eq!(parse(b"{\"taskbar_state\":3,\"icons\":false}"), (3, false));
    assert_eq!(parse(b"{\"taskbar_st"), (0, true));
    check_rules();
    let start = report();
    for i in 1..=10 {
        hide()?;
        // Like the application: Explorer may bring its taskbars back, insist for 1 s at most.
        let mut calm = 0;
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if taskbars().into_iter().any(visible) { calm = 0; rehide(); } else { calm += 1 }
            if calm == 5 { break }
        }
        if calm < 5 || state() != ABS_AUTOHIDE {
            let seen = report();
            restore()?;
            return Err(io::Error::other(format!("toggle {i}, taskbars not hidden: {seen}")));
        }
        restore()?;
        std::thread::sleep(Duration::from_millis(300)); // a late change must show
        if report() != start { return Err(io::Error::other(format!("toggle {i}: {start} becomes {}", report()))) }
    }
    Ok(format!("10 toggles, same state: {start}"))
}
