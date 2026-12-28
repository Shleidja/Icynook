//! The icons near the clock of Windows. Applications announce them to the taskbar only: a window that passes for it
//! listens, hands everything over to the real one, and remembers whom to tell about a right click.
use crate::{apps, shell::overlay, shell};
use std::{collections::HashSet, ffi::c_void, mem, ptr, sync::{atomic::{AtomicBool, AtomicU32, Ordering}, Mutex}, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    System::{DataExchange::COPYDATASTRUCT, LibraryLoader::GetModuleHandleW},
    UI::{
        Shell::{NIF_GUID, NIF_MESSAGE, NIF_STATE, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIS_HIDDEN},
        WindowsAndMessaging::*,
    },
};

/// The title that tells our window from the real taskbar.
pub const TITLE: &str = "Icynook";

#[derive(Clone, Debug, Default, PartialEq)]
struct Icon { window: u32, id: u32, guid: [u8; 16], message: u32, version: u32, hidden: bool }

/// The icon whose menu was asked for, where the click was, and when: past a moment, the question is about the icon near the clock.
static CLICKED: Mutex<Option<(Icon, (i32, i32), Instant)>> = Mutex::new(None);
static ICONS: Mutex<Vec<Icon>> = Mutex::new(vec![]);

fn icons() -> std::sync::MutexGuard<'static, Vec<Icon>> { ICONS.lock().unwrap_or_else(|e| e.into_inner()) }

/// What `Shell_NotifyIcon` sends: a mark, the request, then NOTIFYICONDATAW as 32-bit applications know it.
fn note(list: &mut Vec<Icon>, data: &[u8]) {
    let at = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let (Some(0x3475_3423), Some(request), Some(window), Some(id), Some(flags)) = (at(0), at(4), at(12), at(16), at(20)) else { return };
    let guid: [u8; 16] = data.get(944..960).filter(|_| flags & NIF_GUID != 0).map_or([0; 16], |g| g.try_into().unwrap());
    let known = list.iter().position(|i| if guid != [0; 16] { i.guid == guid } else { (i.window, i.id) == (window, id) });
    if request == NIM_DELETE { if let Some(k) = known { list.remove(k); } return }
    if ![NIM_ADD, NIM_MODIFY, NIM_SETVERSION].contains(&request) { return }
    let k = known.unwrap_or_else(|| { list.push(Icon::default()); list.len() - 1 });
    let i = &mut list[k];
    (i.window, i.id, i.guid) = (window, id, guid);
    if request == NIM_SETVERSION { i.version = at(808).unwrap_or(0); return }
    if flags & NIF_MESSAGE != 0 { i.message = at(24).unwrap_or(0) }
    if flags & NIF_STATE != 0 && at(292).unwrap_or(0) & NIS_HIDDEN != 0 { i.hidden = at(288).unwrap_or(0) & NIS_HIDDEN != 0 }
}

/// `Shell_NotifyIconGetRect`: some applications ask where their icon is, to open their menu there. Windows would give its own
/// taskbar, which is hidden. What it sends: a mark, which corner, two sizes, then the icon. The answer holds the corner.
fn asked_place(data: &[u8], icon: &Icon, at: (i32, i32)) -> Option<isize> {
    let read = |i: usize| data.get(i..i + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let (0x3475_3423, corner @ 1..=2, window, id) = (read(0)?, read(4)?, read(16)?, read(20)?) else { return None };
    let guid: [u8; 16] = data.get(24..40).map_or([0; 16], |g| g.try_into().unwrap());
    if if guid != [0; 16] { guid != icon.guid } else { (window, id) != (icon.window, icon.id) } { return None }
    let half = if corner == 1 { -8 } else { 8 };
    Some(((at.0 + half) as u16 as u32 | ((at.1 + half) as u16 as u32) << 16) as isize)
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_COPYDATA => {
                let c = &*(l as *const COPYDATASTRUCT);
                if !c.lpData.is_null() {
                    let data = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                    if c.dwData == 1 { note(&mut icons(), data) }
                    let clicked = CLICKED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    if let Some(there) = clicked.filter(|(.., when)| c.dwData == 3 && when.elapsed() < Duration::from_secs(3)).and_then(|(i, at, _)| asked_place(data, &i, at)) { return there }
                }
                shell::main_bar().map_or(0, |real| SendMessageW(real, msg, w, l))
            }
            WM_TIMER => {
                cover(h);
                // Only after Explorer restarts: once a second is plenty, and it walks through its taskbar.
                static TICK: AtomicU32 = AtomicU32::new(0);
                if TICK.fetch_add(1, Ordering::Relaxed) % 10 == 0 { overlay::hold() }
                0
            }
            WM_COMMAND | WM_USER.. => { if let Some(real) = shell::main_bar() { PostMessageW(real, msg, w, l); } 0 }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

/// Set while our window leaves the top, so that it does not climb back meanwhile.
static AWAY: AtomicBool = AtomicBool::new(false);

/// For what Icynook itself asks of the taskbar. Through our own window, Explorer takes the room of a dock
/// but never gives back what it no longer needs: these requests must reach it directly.
pub fn aside<T>(ask: impl FnOnce() -> T) -> T {
    let (class, title) = (shell::wide("Shell_TrayWnd"), shell::wide(TITLE));
    let h = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    if h.is_null() { return ask() }
    AWAY.store(true, Ordering::SeqCst);
    unsafe { SetWindowPos(h, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOREDRAW) };
    let answer = ask();
    AWAY.store(false, Ordering::SeqCst);
    unsafe { cover(h) };
    answer
}

/// Windows gives the messages to the first taskbar it finds from the top. Same place, for those who ask where it is.
unsafe fn cover(h: HWND) {
    if AWAY.load(Ordering::SeqCst) { return }
    unsafe {
        let mut r: RECT = mem::zeroed();
        if let Some(real) = shell::main_bar() { GetWindowRect(real, &mut r); }
        SetWindowPos(h, HWND_TOPMOST, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOREDRAW);
    }
}

/// Never shown. Lives as long as the application; without it, the messages reach the taskbar again.
pub fn listen() {
    unsafe {
        let (class, title) = (shell::wide("Shell_TrayWnd"), shell::wide(TITLE));
        let own = GetModuleHandleW(ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: own, lpszClassName: class.as_ptr(), ..mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), own, ptr::null::<c_void>());
        if h.is_null() { return }
        cover(h);
        overlay::relay(h);
        // ponytail: ten times a second, another window on top could take the messages in between. Nothing is lost but our knowledge of an icon.
        SetTimer(h, 1, 100, None);
        // The same call as after a crash of Explorer: every application announces its icon again.
        SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(shell::wide("TaskbarCreated").as_ptr()), 0, 0);
        let mut m: MSG = mem::zeroed();
        while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
    }
}

fn find(exe: &str) -> Option<(Icon, HWND, u32)> {
    let mut all = icons().clone();
    all.sort_by_key(|i| i.hidden);
    all.into_iter().filter(|i| i.message != 0).find_map(|i| {
        let (h, mut pid) = (i.window as i32 as isize as HWND, 0);
        unsafe { GetWindowThreadProcessId(h, &mut pid) };
        (pid != 0 && apps::app_of(pid).is_some_and(|e| apps::stable_exe(&e).eq_ignore_ascii_case(exe))).then_some((i, h, pid))
    })
}

/// Did this application announce an icon?
pub fn known(exe: &str) -> bool { find(exe).is_some() }

/// Opens the menu of the icon of this application, under the mouse, as a right click near the clock would. False if it has none.
pub fn menu(exe: &str) -> bool {
    let Some((i, h, pid)) = find(exe) else { return false };
    unsafe {
        let mut p: POINT = mem::zeroed();
        GetCursorPos(&mut p);
        *CLICKED.lock().unwrap_or_else(|e| e.into_inner()) = Some((i.clone(), (p.x, p.y), Instant::now()));
        let (before, exe) = (visible(), exe.to_owned());
        std::thread::spawn(move || bring_back(&exe, before, (p.x, p.y)));
        AllowSetForegroundWindow(pid); // otherwise its menu does not close at a click elsewhere
        let send = |event: u32| {
            let (w, l) = if i.version >= 4 { ((p.x as u16 as u32 | (p.y as u16 as u32) << 16) as usize, event | (i.id & 0xFFFF) << 16) } else { (i.id as usize, event) };
            PostMessageW(h, i.message, w, l as isize);
        };
        send(WM_RBUTTONDOWN);
        send(WM_RBUTTONUP);
        if i.version >= 3 { send(WM_CONTEXTMENU) }
    }
    true
}

type Edges = (i32, i32, i32, i32);

/// Where a menu goes when it opened away from the click or partly off the screen: against the mouse, and inside. Nothing if it is well placed.
fn menu_spot(m: Edges, at: (i32, i32), screen: Edges) -> Option<(i32, i32)> {
    let near = at.0 >= m.0 - 24 && at.0 <= m.2 + 24 && at.1 >= m.1 - 24 && at.1 <= m.3 + 24;
    if near && m.0 >= screen.0 && m.1 >= screen.1 && m.2 <= screen.2 && m.3 <= screen.3 { return None }
    let (w, h) = (m.2 - m.0, m.3 - m.1);
    let y = if at.1 + h <= screen.3 { at.1 } else { at.1 - h };
    Some((at.0.min(screen.2 - w).max(screen.0), y.min(screen.3 - h).max(screen.1)))
}

fn class(h: HWND) -> String {
    let mut name = [0u16; 64];
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..n.max(0) as usize])
}

fn visible() -> HashSet<isize> {
    unsafe extern "system" fn each(h: HWND, l: isize) -> i32 { unsafe { if IsWindowVisible(h) != 0 { (*(l as *mut HashSet<isize>)).insert(h as isize); } } 1 }
    let mut found = HashSet::new();
    unsafe { EnumWindows(Some(each), &mut found as *mut _ as isize) };
    found
}

/// Waits for the menu of this application, and moves it if it is in the wrong place. Only a small window without a title is one.
fn bring_back(exe: &str, before: HashSet<isize>, at: (i32, i32)) {
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(30));
        // A real menu first. Tooltips and shadows come with it, and are not one.
        let mut new: Vec<(bool, HWND)> = visible().difference(&before).map(|&h| h as HWND).map(|h| (class(h), h))
            .filter(|(c, _)| !["tooltips_class32", "SysShadow"].contains(&c.as_str())).map(|(c, h)| (c != "#32768", h)).collect();
        new.sort();
        for (_, h) in new {
            unsafe {
                let (mut pid, mut r) = (0, mem::zeroed::<RECT>());
                GetWindowThreadProcessId(h, &mut pid);
                if GetWindowRect(h, &mut r) == 0 || GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 { continue }
                let (w, t) = (r.right - r.left, r.bottom - r.top);
                if !(40..900).contains(&w) || !(20..1400).contains(&t) || !apps::app_of(pid).is_some_and(|e| apps::stable_exe(&e).eq_ignore_ascii_case(exe)) { continue }
                let mut m = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..mem::zeroed() };
                GetMonitorInfoW(MonitorFromPoint(POINT { x: at.0, y: at.1 }, MONITOR_DEFAULTTONEAREST), &mut m);
                let s = m.rcMonitor;
                if let Some((x, y)) = menu_spot((r.left, r.top, r.right, r.bottom), at, (s.left, s.top, s.right, s.bottom)) {
                    SetWindowPos(h, ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
                return;
            }
        }
    }
}

pub fn check_rules() {
    // A menu against the click stays. In a corner, on another screen or cut by the edge, it comes back.
    let screen = (0, 0, 1920, 1080);
    assert_eq!(menu_spot((900, 300, 1100, 700), (900, 700), screen), None);
    assert_eq!(menu_spot((1720, 680, 1920, 1080), (900, 600), screen), Some((900, 600)));
    assert_eq!(menu_spot((-400, 0, -200, 400), (1850, 1000), screen), Some((1720, 600)));
    assert_eq!(menu_spot((900, 900, 1100, 1300), (900, 900), screen), Some((900, 500)));
    let mut q = vec![0u8; 40];
    for (i, v) in [(0, 0x3475_3423u32), (4, 1), (16, 77), (20, 5)] { q[i..i + 4].copy_from_slice(&v.to_le_bytes()) }
    let icon = Icon { window: 77, id: 5, ..Default::default() };
    assert_eq!(asked_place(&q, &icon, (108, 208)), Some(200 << 16 | 100));
    assert_eq!((asked_place(&q, &Icon::default(), (0, 0)), asked_place(&q[..18], &icon, (0, 0))), (None, None));
    let mut d = vec![0u8; 968];
    let put = |d: &mut Vec<u8>, i: usize, v: u32| d[i..i + 4].copy_from_slice(&v.to_le_bytes());
    for (i, v) in [(0, 0x3475_3423), (4, NIM_ADD), (12, 77), (16, 5), (20, NIF_MESSAGE), (24, 1025)] { put(&mut d, i, v) }
    let mut list = vec![];
    note(&mut list, &d);
    put(&mut d, 4, NIM_SETVERSION); put(&mut d, 808, 4);
    note(&mut list, &d);
    assert_eq!(list, [Icon { window: 77, id: 5, message: 1025, version: 4, ..Default::default() }]);
    note(&mut list, &d[..18]); // cut short
    assert_eq!(list.len(), 1);
    put(&mut d, 4, NIM_DELETE);
    note(&mut list, &d);
    assert!(list.is_empty());
}
