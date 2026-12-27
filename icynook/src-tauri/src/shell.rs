//! Masquer la barre des tâches, et surtout la rendre.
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

/// Le mode est-il actif ? Le verrou évite qu'une barre soit remasquée pendant qu'on la rend.
static ACTIVE: Mutex<bool> = Mutex::new(false);

fn active() -> std::sync::MutexGuard<'static, bool> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn is_active() -> bool {
    *active()
}

/// %APPDATA%\Icynook, créé au besoin.
pub fn data_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA introuvable"))?;
    let dir = PathBuf::from(base).join("Icynook");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Jamais de fichier à moitié écrit : on écrit à côté, puis on remplace.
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

/// La barre principale et celle de chaque écran secondaire.
fn taskbars() -> Vec<HWND> {
    let mut found = vec![];
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let class = wide(class);
        let mut h: HWND = ptr::null_mut();
        loop {
            h = unsafe { FindWindowExW(ptr::null_mut(), h, class.as_ptr(), ptr::null()) };
            if h.is_null() { break }
            found.push(h);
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

/// La liste d'icônes du bureau. Le fond d'écran, Windows ou Wallpaper Engine, est une autre fenêtre.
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

/// Montre-t-on les icônes ? IsWindowVisible dépend aussi des fenêtres parentes : on lit le style.
fn desk_shown() -> bool {
    desk_icons().is_some_and(|h| unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & WS_VISIBLE != 0)
}

/// Masque ou remontre les icônes du bureau, mode actif seulement. Celles que tu cachais déjà dans Windows le restent.
pub fn show_desk(on: bool) {
    let mode = active();
    if !*mode || on == desk_shown() { return }
    if on && !snapshot_path().and_then(fs::read).is_ok_and(|b| parse(&b).1) { return }
    if let Some(h) = desk_icons() { unsafe { ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE }) }; }
}

pub fn report() -> String {
    let bars: Vec<_> = taskbars().into_iter().map(visible).collect();
    let saved = snapshot_path().is_ok_and(|p| p.exists());
    format!("etat={} visibles={bars:?} sauvegarde={saved} icones={}", state(), desk_shown())
}

/// Sauvegarde d'abord. Sans sauvegarde écrite, on ne touche à rien.
pub fn hide() -> io::Result<()> {
    let mut on = active();
    if taskbars().is_empty() { return Err(io::Error::other("barre des tâches introuvable")) }
    let path = snapshot_path()?;
    // Une sauvegarde déjà là vient d'un arrêt brutal : c'est elle, le véritable état d'origine.
    if !path.exists() {
        write_atomic(&path, serde_json::json!({ "taskbar_state": state(), "icones": desk_shown() }).to_string().as_bytes())?;
    }
    set_state(ABS_AUTOHIDE);
    for h in taskbars() { unsafe { ShowWindow(h, SW_HIDE) }; }
    *on = true;
    Ok(())
}

/// L'Explorateur recrée ses barres quand il redémarre ou qu'un écran arrive : on les remasque.
/// Répond vrai s'il a fallu le faire.
pub fn rehide() -> bool {
    let on = active();
    if !*on { return false }
    let shown = peeking();
    let back: Vec<HWND> = taskbars().into_iter().filter(|&h| visible(h) && Some(h) != shown).collect();
    // Asynchrone : un Explorateur figé ne doit pas nous bloquer.
    for &h in &back { unsafe { ShowWindowAsync(h, SW_HIDE) }; }
    !back.is_empty()
}

/// Tant qu'elle est là, la barre principale est rendue pour ses icônes de notification.
static PEEK: Mutex<Option<Instant>> = Mutex::new(None);

fn main_bar() -> Option<HWND> {
    let h = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), ptr::null()) };
    (!h.is_null()).then_some(h)
}

/// Montre la barre des tâches principale cinq secondes, ou plus si la souris est dessus.
/// Répond sa fenêtre : lui donner la main la fait sortir du bord de l'écran.
pub fn peek() -> Option<HWND> {
    if !*active() { return None }
    let h = main_bar()?;
    *PEEK.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(5));
    unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
    Some(h)
}

/// La barre montrée en ce moment, s'il y en a une.
pub fn peeking() -> Option<HWND> {
    let mut until = PEEK.lock().unwrap_or_else(|e| e.into_inner());
    let (end, h) = ((*until)?, main_bar()?);
    let (mut p, mut r) = (POINT { x: 0, y: 0 }, unsafe { mem::zeroed::<RECT>() });
    let over = unsafe { GetCursorPos(&mut p) != 0 && GetWindowRect(h, &mut r) != 0 }
        && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
    if over || Instant::now() < end { return Some(h) }
    *until = None;
    // Masquée ici : ce n'est pas un retour surprise de l'Explorateur.
    unsafe { ShowWindow(h, SW_HIDE) };
    None
}

/// Appuie sur un raccourci clavier, comme Win+A, puis relâche tout.
pub fn press(keys: &[u16]) {
    let key = |vk: u16, up: bool| {
        let mut i: INPUT = unsafe { mem::zeroed() };
        i.r#type = INPUT_KEYBOARD;
        i.Anonymous.ki.wVk = vk;
        i.Anonymous.ki.dwFlags = if up { KEYEVENTF_KEYUP } else { 0 };
        i
    };
    let all: Vec<INPUT> = keys.iter().map(|&k| key(k, false)).chain(keys.iter().rev().map(|&k| key(k, true))).collect();
    unsafe { SendInput(all.len() as u32, all.as_ptr(), mem::size_of::<INPUT>() as i32) };
}

/// Mode éteint : finit une restauration que l'Explorateur a gênée, par exemple en escamotant
/// une barre juste après. Ne fait rien si tout est déjà en place.
pub fn reshow() {
    let on = active();
    if !*on { let _ = put_back(); }
}

/// État des barres, et icônes du bureau affichées ou non.
/// Fichier abîmé : barre toujours visible et icônes affichées, les réglages par défaut de Windows.
fn parse(saved: &[u8]) -> (u32, bool) {
    let v: serde_json::Value = serde_json::from_slice(saved).unwrap_or_default();
    (v["taskbar_state"].as_u64().unwrap_or(0) as u32, v["icones"].as_bool().unwrap_or(true))
}

/// Rend les barres visibles dans tous les cas, puis remet l'état sauvegardé s'il existe.
/// Sans effet si tout est déjà en place : on peut l'appeler plusieurs fois.
pub fn restore() -> io::Result<()> {
    let mut on = active();
    *on = false;
    *PEEK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    put_back()
}

/// Avec le verrou d'ACTIVE, pour ne pas croiser un allumage.
fn put_back() -> io::Result<()> {
    for h in taskbars() { if !visible(h) { unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) }; } }
    let path = snapshot_path()?;
    if !path.exists() { return Ok(()) }
    let (saved, icons) = parse(&fs::read(&path).unwrap_or_default());
    if icons && !desk_shown() { if let Some(h) = desk_icons() { unsafe { ShowWindow(h, SW_SHOWNA) }; } }
    set_state(saved);
    // La sauvegarde ne disparaît que si Windows confirme : sinon on pourra réessayer.
    if state() != saved || !taskbars().into_iter().all(visible) || (icons && !desk_shown()) {
        return Err(io::Error::other(format!("restauration incomplète : {}", report())));
    }
    fs::remove_file(path)
}

/// Réserve une bande au bord de l'écran : les fenêtres agrandies s'arrêtent avant le dock.
/// `edge` : un des ABE_*. Rappeler avec une autre bande la déplace.
pub fn reserve(owner: HWND, edge: u32, band: RECT) {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    d.hWnd = owner;
    d.uCallbackMessage = WM_APP + 1;
    unsafe { SHAppBarMessage(ABM_NEW, &mut d) }; // refusé si déjà inscrit, sans conséquence
    d.uEdge = edge;
    d.rc = band;
    unsafe {
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        d.rc = band; // la barre des tâches est masquée : on garde le bord de l'écran
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
}

pub fn release(owner: HWND) {
    let mut d: APPBARDATA = unsafe { mem::zeroed() };
    d.cbSize = mem::size_of::<APPBARDATA>() as u32;
    d.hWnd = owner;
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut d) };
}

/// Processus gardien. Il écoute Ctrl+Alt+Maj+M et surveille l'application :
/// - raccourci : il demande la bascule ; sans réponse en 2 s, il arrête l'application et restaure ;
/// - application arrêtée, quelle qu'en soit la raison : il restaure.
pub fn watch(pid: u32) -> io::Result<()> {
    unsafe {
        CreateMutexW(ptr::null(), 0, wide(GUARD).as_ptr()); // tenu jusqu'à la fin du gardien, voir quit_running
        let app = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
        if app.is_null() { return restore() }
        if RegisterHotKey(ptr::null_mut(), 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, b'M' as u32) == 0 {
            return Err(io::Error::other("raccourci déjà pris"));
        }
        let say = |s: &str| { let mut o = io::stdout(); let _ = writeln!(o, "{s}").and_then(|_| o.flush()); };
        let (tx, answers) = mpsc::channel();
        std::thread::spawn(move || for l in io::stdin().lock().lines().map_while(Result::ok) { if tx.send(l).is_err() { break } });
        say("pret");
        'wait: loop {
            if MsgWaitForMultipleObjects(1, &app, 0, INFINITE, QS_ALLINPUT) == WAIT_OBJECT_0 { break }
            let mut m: MSG = mem::zeroed();
            while PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message != WM_HOTKEY { continue }
                while answers.try_recv().is_ok() {} // une réponse en retard ne compte pas
                say("bascule");
                if answers.recv_timeout(Duration::from_secs(2)).is_err() {
                    TerminateProcess(app, 1);
                    WaitForSingleObject(app, 5000);
                    break 'wait;
                }
            }
        }
        UnregisterHotKey(ptr::null_mut(), 1); // libre pour un Icynook relancé tout de suite
        CloseHandle(app);
    }
    restore_firmly()
}

/// Noms par lesquels les copies de Icynook se reconnaissent et se parlent.
pub const APP: &str = "Local\\Icynook";
const GUARD: &str = "Local\\IcynookGardien";
const QUIT: &str = "Local\\IcynookQuitter";
const OPEN: &str = "Local\\IcynookOuvrir";

fn running(name: &str) -> bool {
    let h = unsafe { OpenMutexW(PROCESS_SYNCHRONIZE, 0, wide(name).as_ptr()) };
    if !h.is_null() { unsafe { CloseHandle(h) }; }
    !h.is_null()
}

/// Attend les demandes des autres copies : ouvrir les réglages, ou quitter. Sur un fil à part.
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

/// Une deuxième copie qu'on lance demande à la première d'ouvrir ses réglages.
pub fn ask_open() {
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    ask(OPEN);
}

/// Pour l'installateur : ferme Icynook et son gardien, et ne rend la main qu'une fois le bureau rétabli.
pub fn quit_running() -> io::Result<()> {
    let gone = |tries: u32| (0..tries).any(|_| {
        if !running(APP) && !running(GUARD) { return true }
        std::thread::sleep(Duration::from_millis(250));
        false
    });
    if running(APP) && !(ask(QUIT) && gone(60)) {
        // Figée : on l'arrête, et son gardien rend le bureau.
        let glass = unsafe { FindWindowW(wide("IcynookVerre").as_ptr(), ptr::null()) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(glass, &mut pid) };
        let p = unsafe { OpenProcess(PROCESS_TERMINATE, 0, pid) };
        if !p.is_null() { unsafe { TerminateProcess(p, 1); CloseHandle(p) }; }
    }
    if !gone(60) { return Err(io::Error::other("Icynook ne se ferme pas")) }
    restore()
}

/// À l'ouverture de session, Icynook peut démarrer avant que la barre des tâches existe.
pub fn wait_taskbar() {
    for _ in 0..60 {
        if !taskbars().is_empty() { return }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Restaure et insiste cinq secondes : l'Explorateur peut être occupé, ou finir d'escamoter
/// une barre qu'on vient de lui rendre. S'arrête si Icynook a été relancé entre-temps.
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
    crate::desktop::check_rules();
    use crate::{apps::same_app, config::Config};
    assert!(same_app(r"C:\Users\x\AppData\Local\Discord\Discord.exe", r"C:\Users\x\AppData\Local\Discord\app-1.0.9\Discord.exe"));
    assert!(same_app(r"C:\Windows\explorer.exe", r"C:\WINDOWS\Explorer.EXE"));
    assert!(!same_app(r"C:\Windows\explorer.exe", r"C:\Windows\System32\notepad.exe"));
    assert!(!same_app(r"C:\Program Files\outil.exe", r"C:\Program Files\Autre\autre.exe"));
    assert!(!same_app(r"C:\Program Files\Steam\steam.exe", r"C:\Program Files\Steam\steamapps\common\Jeu\jeu.exe"));
    assert_eq!(crate::apps::stable_exe(r"C:\P\Steam\bin\cef\cef.win64\steamwebhelper.exe"), r"C:\P\Steam\steam.exe");
    assert!(!same_app("", r"C:\a\b\c.exe"));
    // Séparer, régler, lier puis séparer redonne les réglages propres à l'écran.
    let mut c = Config::parse(b"{\"commun\":{\"taille\":999}}").unwrap();
    assert_eq!(c.commun.taille, 64);
    c.dock_mut("B").taille = 40;
    assert_eq!((c.dock("A").taille, c.dock("B").taille), (64, 40));
    c.lies = true;
    c.dock_mut("B").taille = 50;
    assert_eq!((c.dock("A").taille, c.dock("B").taille), (50, 50));
    c.lies = false;
    assert_eq!(c.dock("B").taille, 40);
    assert!(Config::parse(b"{\"commun\":").is_err());
    // La page de réglages ne peut changer que des valeurs connues, du bon type.
    let patch = |t: &str| crate::config::patched(&c.commun, &serde_json::from_str(t).unwrap());
    assert_eq!(patch("{\"taille\":44,\"position\":\"gauche\"}").unwrap().taille, 44);
    for bad in ["{\"inconnu\":1}", "{\"taille\":\"grand\"}", "{\"position\":\"haut\"}", "{\"epingles\":[]}"] { assert!(patch(bad).is_err(), "{bad}") }
}

/// Dix bascules : l'état final doit être celui de départ.
pub fn selftest() -> io::Result<String> {
    assert_eq!(parse(b"{\"taskbar_state\":3,\"icones\":false}"), (3, false));
    assert_eq!(parse(b"{\"taskbar_st"), (0, true));
    check_rules();
    let start = report();
    for i in 1..=10 {
        hide()?;
        // Comme l'application : l'Explorateur peut ramener ses barres, on insiste 1 s au plus.
        let mut calm = 0;
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if taskbars().into_iter().any(visible) { calm = 0; rehide(); } else { calm += 1 }
            if calm == 5 { break }
        }
        if calm < 5 || state() != ABS_AUTOHIDE {
            let seen = report();
            restore()?;
            return Err(io::Error::other(format!("bascule {i}, barres non masquées : {seen}")));
        }
        restore()?;
        std::thread::sleep(Duration::from_millis(300)); // un changement tardif doit se voir
        if report() != start { return Err(io::Error::other(format!("bascule {i} : {start} devient {}", report()))) }
    }
    Ok(format!("10 bascules, état identique : {start}"))
}
