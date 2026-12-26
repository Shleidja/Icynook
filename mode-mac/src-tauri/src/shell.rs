//! Masquer la barre des tâches, et surtout la rendre.
use std::{
    fs,
    io::{self, BufRead, Write},
    mem,
    path::PathBuf,
    ptr,
    sync::{mpsc, Mutex},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE},
    UI::{
        Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT},
        Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA},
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

fn snapshot_path() -> io::Result<PathBuf> {
    let base = std::env::var_os("APPDATA").ok_or_else(|| io::Error::other("APPDATA introuvable"))?;
    Ok(PathBuf::from(base).join("ModeMac").join("snapshot.json"))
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

pub fn report() -> String {
    let bars: Vec<_> = taskbars().into_iter().map(visible).collect();
    let saved = snapshot_path().is_ok_and(|p| p.exists());
    format!("etat={} visibles={bars:?} sauvegarde={saved}", state())
}

/// Sauvegarde d'abord. Sans sauvegarde écrite, on ne touche à rien.
pub fn hide() -> io::Result<()> {
    let mut on = active();
    if taskbars().is_empty() { return Err(io::Error::other("barre des tâches introuvable")) }
    let path = snapshot_path()?;
    // Une sauvegarde déjà là vient d'un arrêt brutal : c'est elle, le véritable état d'origine.
    if !path.exists() {
        fs::create_dir_all(path.parent().unwrap())?;
        let tmp = path.with_extension("tmp");
        let f = fs::File::create(&tmp)?;
        serde_json::to_writer(&f, &serde_json::json!({ "taskbar_state": state() }))?;
        f.sync_all()?;
        drop(f);
        fs::rename(tmp, &path)?; // jamais de sauvegarde à moitié écrite
    }
    set_state(ABS_AUTOHIDE);
    for h in taskbars() { unsafe { ShowWindow(h, SW_HIDE) }; }
    *on = true;
    Ok(())
}

/// L'Explorateur recrée ses barres quand il redémarre ou qu'un écran arrive : on les remasque.
pub fn rehide() {
    let on = active();
    if !*on { return }
    // Asynchrone : un Explorateur figé ne doit pas nous bloquer.
    for h in taskbars() { if visible(h) { unsafe { ShowWindowAsync(h, SW_HIDE) }; } }
}

fn parse(saved: &[u8]) -> u32 {
    serde_json::from_slice::<serde_json::Value>(saved).ok()
        .and_then(|v| v["taskbar_state"].as_u64())
        .unwrap_or(0) as u32 // fichier abîmé : barre toujours visible, le réglage par défaut de Windows
}

/// Rend les barres visibles dans tous les cas, puis remet l'état sauvegardé s'il existe.
/// Sans effet si tout est déjà en place : on peut l'appeler plusieurs fois.
pub fn restore() -> io::Result<()> {
    let mut on = active();
    *on = false;
    for h in taskbars() { if !visible(h) { unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) }; } }
    let path = snapshot_path()?;
    if !path.exists() { return Ok(()) }
    let saved = parse(&fs::read(&path).unwrap_or_default());
    set_state(saved);
    // La sauvegarde ne disparaît que si Windows confirme : sinon on pourra réessayer.
    if state() != saved || !taskbars().into_iter().all(visible) {
        return Err(io::Error::other(format!("restauration incomplète : {}", report())));
    }
    fs::remove_file(path)
}

/// Processus gardien. Il écoute Ctrl+Alt+Maj+M et surveille l'application :
/// - raccourci : il demande la bascule ; sans réponse en 2 s, il arrête l'application et restaure ;
/// - application arrêtée, quelle qu'en soit la raison : il restaure.
pub fn watch(pid: u32) -> io::Result<()> {
    unsafe {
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
        CloseHandle(app);
    }
    // L'Explorateur peut être occupé, surtout s'il redémarre au même moment.
    for _ in 0..10 {
        if restore().is_ok() { return Ok(()) }
        std::thread::sleep(Duration::from_millis(500));
    }
    restore()
}

/// Dix bascules : l'état final doit être celui de départ.
pub fn selftest() -> io::Result<String> {
    assert_eq!(parse(b"{\"taskbar_state\":3}"), 3);
    assert_eq!(parse(b"{\"taskbar_st"), 0);
    let start = report();
    for i in 1..=10 {
        hide()?;
        // Comme l'application : l'Explorateur peut ramener ses barres, on insiste 1 s au plus.
        let mut calm = 0;
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(50));
            if taskbars().into_iter().any(visible) { calm = 0; rehide() } else { calm += 1 }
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
