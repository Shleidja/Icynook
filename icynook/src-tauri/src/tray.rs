//! The icons near the clock of Windows. Applications announce them to the taskbar only: a window that passes for it
//! listens, hands everything over to the real one, and remembers whom to tell about a right click.
use crate::{apps, shell};
use std::{ffi::c_void, mem, ptr, sync::Mutex};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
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

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        match msg {
            WM_COPYDATA => {
                let c = &*(l as *const COPYDATASTRUCT);
                if c.dwData == 1 && !c.lpData.is_null() { note(&mut icons(), std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)) }
                shell::main_bar().map_or(0, |real| SendMessageW(real, msg, w, l))
            }
            WM_TIMER => { cover(h); 0 }
            WM_COMMAND | WM_USER.. => { if let Some(real) = shell::main_bar() { PostMessageW(real, msg, w, l); } 0 }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

/// Windows gives the messages to the first taskbar it finds from the top. Same place, for those who ask where it is.
unsafe fn cover(h: HWND) {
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

pub fn check_rules() {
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
