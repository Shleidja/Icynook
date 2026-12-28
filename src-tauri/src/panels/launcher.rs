//! The start menu and the search: applications, files, power, and the keys that open them.
use crate::{apps, config::{Pin, SearchKey}, dock::{self, Docks, Item}, shell, warn};
use serde::Serialize;
use std::{os::windows::process::CommandExt, process::Command, sync::{atomic::{AtomicBool, AtomicU32, Ordering}, Mutex}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::{
    core::{w, Result, BSTR, GUID, HSTRING, PCWSTR},
    Win32::{
        Foundation::{LPARAM, LRESULT, POINT, WPARAM},
        System::{
            Com::{CLSIDFromProgID, CoCreateInstance, IDispatch, CLSCTX_ALL, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPPARAMS},
            Shutdown::LockWorkStation, Threading::GetCurrentThreadId, Variant::VARIANT,
        },
        UI::{
            Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_LWIN, VK_RWIN, VK_SPACE},
            Shell::{IEnumShellItems, IShellItem, SHCreateItemFromParsingName, BHID_EnumItems, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING},
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Serialize)]
pub struct Entry { pub key: String, pub name: String, #[serde(skip_serializing_if = "String::is_empty")] detail: String }

impl Entry { pub fn new(key: String, name: String) -> Self { Self { key, name, detail: String::new() } } }

static KNOWN: Mutex<Option<(Instant, Vec<Entry>)>> = Mutex::new(None);
fn known() -> std::sync::MutexGuard<'static, Option<(Instant, Vec<Entry>)>> { KNOWN.lock().unwrap_or_else(|e| e.into_inner()) }

/// Every application of the Windows start menu, by name. Reading 200 names takes most of a second:
/// the last list is given at once, and read again behind it when it is old.
pub fn all_apps() -> Result<Vec<Entry>> {
    let last = known().clone();
    let Some((when, list)) = last else { return read_apps() };
    if when.elapsed() > Duration::from_secs(60) { std::thread::spawn(|| { apps::com(); let _ = read_apps(); }); }
    Ok(list)
}

fn read_apps() -> Result<Vec<Entry>> {
    let mut list = vec![];
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let all: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut one = [None];
        while all.Next(&mut one, None).is_ok() {
            let Some(i) = one[0].take() else { break };
            let (Some(id), Some(name)) = (apps::take(i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)?), apps::take(i.GetDisplayName(SIGDN_NORMALDISPLAY)?)) else { continue };
            list.push(Entry { key: format!("shell:AppsFolder\\{id}"), name, detail: String::new() });
        }
    }
    list.sort_by_key(|e| e.name.to_lowercase());
    list.dedup_by(|a, b| a.key == b.key);
    *known() = Some((Instant::now(), list.clone()));
    Ok(list)
}

#[derive(Serialize)]
pub struct Start { apps: Vec<Entry>, pinned: Vec<Entry>, all: bool }

/// Applications of the start menu, and the ones kept at the front. The page may then open these, and only these.
#[tauri::command]
pub async fn start(app: AppHandle, win: WebviewWindow) -> std::result::Result<Start, String> {
    apps::com();
    let apps = all_apps().map_err(|e| e.to_string())?;
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let pins = s.cfg.start.clone().unwrap_or_else(|| s.cfg.shared.pins.clone());
    s.offer(win.label(), apps.iter().map(|a| Item::place(&a.key, a.name.clone(), "app")).chain(pins.iter().map(Item::from)));
    Ok(Start { apps, all: s.cfg.start_all, pinned: pins.into_iter().map(|p| Entry { key: p.exe, name: p.name, detail: String::new() }).collect() })
}

/// Keeps an application at the front of the start menu, or not any more.
#[tauri::command]
pub fn pin_start(app: AppHandle, win: WebviewWindow, key: String) -> std::result::Result<(), String> {
    let item = dock::find(&app, win.label(), &key)?;
    dock::update(&app, |c| {
        let mut pins = c.start.take().unwrap_or_else(|| c.shared.pins.clone());
        let before = pins.len();
        pins.retain(|p| p.exe != key);
        if pins.len() == before { pins.push(Pin { name: item.name, launch: item.launch, exe: key }) }
        c.start = Some(pins);
        Ok(())
    })
}

/// The applications at the front of the start menu, in order, from those the page was given.
#[tauri::command]
pub fn set_start(app: AppHandle, win: WebviewWindow, keys: Vec<String>) -> std::result::Result<(), String> {
    let found: Vec<_> = keys.into_iter().map(|key| (dock::find(&app, win.label(), &key), key)).collect();
    dock::update(&app, |c| {
        // One already there keeps the way it starts: a browser with its profile, for example.
        let now = c.start.take().unwrap_or_else(|| c.shared.pins.clone());
        c.start = Some(found.into_iter().filter_map(|(item, key)| now.iter().find(|p| p.exe == key).cloned()
            .or_else(|| item.ok().map(|i| Pin { name: i.name, launch: i.launch, exe: key }))).collect());
        Ok(())
    })
}

/// Calls a method, or reads a property, of an object made for scripts.
fn call(o: &IDispatch, name: &str, flags: DISPATCH_FLAGS, args: &[VARIANT]) -> Result<VARIANT> {
    unsafe {
        let (name, mut id, mut out) = (HSTRING::from(name), 0, VARIANT::default());
        o.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id)?;
        let mut args: Vec<VARIANT> = args.iter().rev().cloned().collect();
        let p = DISPPARAMS { rgvarg: args.as_mut_ptr(), cArgs: args.len() as u32, ..Default::default() };
        o.Invoke(id, &GUID::zeroed(), 0, flags, &p, Some(&mut out), None, None)?;
        Ok(out)
    }
}

/// What may go inside the quotes of the index language.
fn quoted(text: &str) -> String { text.chars().filter(|c| !"%_[]^\"".contains(*c) && !c.is_control()).take(80).collect::<String>().replace('\'', "''") }

/// Files programs keep for themselves: hidden folders, caches, libraries.
fn technical(path: &str) -> bool {
    let p = path.to_lowercase();
    ["\\.", "\\appdata\\", "\\programdata\\", "\\node_modules\\", "\\__pycache__\\", "\\site-packages\\", "\\windows\\", "\\program files"].iter().any(|t| p.contains(t))
}

/// "file:C:/Users/a" as a path. The path Windows displays is translated (C:\\Utilisateurs) and cannot be opened.
fn real_path(url: &str) -> String { url.trim_start_matches("file:").replace('/', "\\") }

/// Files whose name contains every word, most recent first, from the Windows index.
fn indexed(text: &str) -> Result<Vec<Entry>> {
    let words: String = text.split_whitespace().map(quoted).filter(|w| !w.is_empty()).map(|w| format!(" AND System.FileName LIKE '%{w}%'")).collect();
    if words.is_empty() { return Ok(vec![]) }
    let get = |o: &IDispatch, name: &str, args: &[VARIANT]| call(o, name, DISPATCH_PROPERTYGET | DISPATCH_METHOD, args);
    let base: IDispatch = unsafe { CoCreateInstance(&CLSIDFromProgID(w!("ADODB.Connection"))?, None, CLSCTX_ALL)? };
    call(&base, "Open", DISPATCH_METHOD, &["Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into()])?;
    let rows = IDispatch::try_from(&call(&base, "Execute", DISPATCH_METHOD, &[VARIANT::from(BSTR::from(format!(
        "SELECT TOP 200 System.ItemUrl, System.ItemNameDisplay FROM SYSTEMINDEX WHERE SCOPE='file:'{words} ORDER BY System.DateModified DESC")))])?)?;
    let mut found = vec![];
    while found.len() < 6 && !bool::try_from(&get(&rows, "EOF", &[])?)? {
        let fields = IDispatch::try_from(&get(&rows, "Fields", &[])?)?;
        let text = |i: i32| -> Result<String> { Ok(BSTR::try_from(&get(&IDispatch::try_from(&get(&fields, "Item", &[i.into()])?)?, "Value", &[])?)?.to_string()) };
        if let Some((key, name)) = text(0).ok().map(|u| real_path(&u)).zip(text(1).ok()).filter(|(k, _)| !technical(k)) {
            let detail = std::path::Path::new(&key).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            found.push(Entry { key, name, detail });
        }
        call(&rows, "MoveNext", DISPATCH_METHOD, &[])?;
    }
    let _ = call(&base, "Close", DISPATCH_METHOD, &[]);
    Ok(found)
}

#[tauri::command]
pub async fn find_files(app: AppHandle, win: WebviewWindow, text: String) -> std::result::Result<Vec<Entry>, String> {
    apps::com();
    let found = indexed(&text).map_err(|e| e.to_string())?;
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    if let Some(l) = s.items.get_mut(win.label()) { l.retain(|i| i.kind != "file") }
    s.offer(win.label(), found.iter().map(|f| Item::place(&f.key, f.name.clone(), "file")));
    Ok(found)
}

/// A page of the Windows settings, or a search on the Web. Nothing else can be opened this way.
#[tauri::command]
pub fn open_link(target: String) -> std::result::Result<(), String> {
    if !allowed(&target) { return Err("address refused".into()) }
    std::thread::spawn(move || if let Err(e) = apps::launch(&target) { warn(e) });
    Ok(())
}

fn allowed(target: &str) -> bool {
    target == "ms-availablenetworks:"
        || target.strip_prefix("ms-settings:").is_some_and(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        || target.strip_prefix("https://www.google.com/search?q=").is_some_and(|q| q.chars().all(|c| c.is_ascii_alphanumeric() || "%-_.!~*'()".contains(c)))
}

#[tauri::command]
pub fn power(app: AppHandle, action: String) -> std::result::Result<(), String> {
    let run = |program: &str, args: &[&str]| Command::new(program).args(args).creation_flags(0x0800_0000).spawn().map(drop).map_err(|e| e.to_string());
    match action.as_str() {
        "lock" => unsafe { LockWorkStation() }.map_err(|e| e.to_string()),
        "sleep" => run("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]),
        // The Windows desktop comes back first: the next session starts clean.
        "restart" | "shutdown" => {
            run("shutdown.exe", if action == "restart" { &["/r", "/t", "2"] } else { &["/s", "/hybrid", "/t", "2"] })?;
            let h = app.clone();
            app.run_on_main_thread(move || crate::quit(&h)).map_err(|e| e.to_string())
        }
        _ => Err("unknown action".into()),
    }
}

/// Window that had the keyboard before a panel took it.
static BEFORE: Mutex<isize> = Mutex::new(0);

/// Gives the keyboard to the bar for a panel with a text field, then gives it back.
#[tauri::command]
pub fn keyboard(app: AppHandle, win: WebviewWindow, on: bool) -> std::result::Result<(), String> {
    let e = |e: tauri::Error| e.to_string();
    let me = win.hwnd().map_err(e)?.0 as isize;
    dock::set_panel(&app, win.label(), on);
    if on {
        let front = apps::foreground();
        if front != me { *BEFORE.lock().unwrap_or_else(|e| e.into_inner()) = front; }
        win.set_focusable(true).map_err(e)?;
        apps::focus(me);
        win.set_focus().map_err(e)
    } else {
        // Only if nobody else took it: a click elsewhere already chose.
        if apps::foreground() == me { apps::focus(*BEFORE.lock().unwrap_or_else(|e| e.into_inner())) }
        win.set_focusable(false).map_err(e)
    }
}

/// Opens a panel on the screen where the mouse is. Again, and it closes. Over a full screen application,
/// the dock and the bar of that screen come with it.
pub fn open(app: &AppHandle, panel: &str) -> bool {
    if !shell::is_active() { return false }
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    let screen = {
        let docks = app.state::<Docks>();
        let s = docks.get();
        let at = |r: (i32, i32, i32, i32)| p.x >= r.0 && p.x < r.0 + r.2 && p.y >= r.1 && p.y < r.1 + r.3;
        s.screens.iter().find(|x| at(x.rect)).or(s.screens.first()).map(|x| (x.bar.clone(), x.label.clone(), s.full.contains(&x.label) || s.under.contains(&x.label)))
    };
    let Some((bar, label, full)) = screen else { return false };
    let Some(win) = app.get_webview_window(&bar) else { return false };
    if full { dock::call_over(app, &label) }
    win.eval(format!("window.summon && summon('{panel}')")).is_ok()
}

// ---- Keys

/// A key that means nothing: Windows then believes the Windows key was used in a shortcut.
const NOTHING: u16 = 0xE8;
const SEARCH: i32 = 7;
const START: u32 = WM_APP + 1;
const MASK: u32 = WM_APP + 2;
/// The Windows key went down, and no other key since.
static ALONE: AtomicBool = AtomicBool::new(false);
/// It is down: held, it repeats itself.
static HELD: AtomicBool = AtomicBool::new(false);
static KEYS_THREAD: AtomicU32 = AtomicU32::new(0);

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        let (down, win) = (matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN), k.vkCode == VK_LWIN.0 as u32 || k.vkCode == VK_RWIN.0 as u32);
        if k.dwExtraInfo != shell::OURS {
            let post = |m| { let _ = unsafe { PostThreadMessageW(KEYS_THREAD.load(Ordering::Relaxed), m, WPARAM(0), LPARAM(0)) }; };
            if down {
                // As soon as the Windows key goes down: once it is released, it is too late for another key to count.
                if win && !HELD.swap(true, Ordering::Relaxed) && shell::is_active() { post(MASK) }
                ALONE.store(win, Ordering::Relaxed);
            } else if win {
                HELD.store(false, Ordering::Relaxed);
                if ALONE.swap(false, Ordering::Relaxed) && shell::is_active() { post(START) }
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Listens to the shortcut of the search, and to the Windows key if asked. Follows the settings.
pub fn watch_keys(app: AppHandle) {
    KEYS_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    let (mut key, mut hook): (SearchKey, Option<HHOOK>) = (SearchKey::None, None);
    let _ = unsafe { SetTimer(None, 0, 1000, None) };
    let mut m = MSG::default();
    while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
        match m.message {
            WM_HOTKEY => { open(&app, "search"); }
            MASK => shell::press(&[NOTHING]),
            // No screen to open it on: the Windows key does what it always did.
            START => if !open(&app, "start") { shell::press(&[VK_LWIN.0]) },
            _ => {}
        }
        // Mode off or option off: nothing listens any more.
        let (want, win) = { let d = app.state::<Docks>(); let s = d.get(); if shell::is_active() { (s.cfg.search_key, s.cfg.windows_key) } else { (SearchKey::None, false) } };
        if want != key {
            let _ = unsafe { UnregisterHotKey(None, SEARCH) };
            let with = match want { SearchKey::Alt => Some(MOD_ALT), SearchKey::Ctrl => Some(MOD_CONTROL), SearchKey::None => None };
            // Taken by another application: try again at the next turn, it may leave.
            key = if with.is_none_or(|w| unsafe { RegisterHotKey(None, SEARCH, w | MOD_NOREPEAT, VK_SPACE.0 as u32) }.is_ok()) { want } else { SearchKey::None };
        }
        if win != hook.is_some() {
            hook = match hook.take() {
                Some(h) => { let _ = unsafe { UnhookWindowsHookEx(h) }; None }
                None => unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0) }.ok(),
            };
        }
    }
}

pub fn check_rules() {
    assert_eq!(real_path("file:C:/Users/a/été.txt"), r"C:\Users\a\été.txt");
    assert!(technical(r"C:\Users\a\.cargo\x.rs") && technical(r"C:\Program Files (x86)\a\b.txt") && !technical(r"C:\Users\a\Documents\notes.v2.txt"));
    assert_eq!(quoted("l'été 100%_[x]\""), "l''été 100x");
    assert!(allowed("ms-settings:sound") && allowed("https://www.google.com/search?q=%C3%A9t%C3%A9%20chaud"));
    assert!(!allowed("ms-settings:sound&calc") && !allowed("https://www.google.com/search?q=a&b") && !allowed("file:///C:/x") && !allowed("cmd.exe"));
}

