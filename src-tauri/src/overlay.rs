//! The badges applications draw on their taskbar button, such as Discord's number. Applications send them to the
//! window that Explorer's taskbar names in `TaskbandHWND`: we name ours there, keep the pictures and hand every
//! message over to Explorer. The idea of RetroBar and Cairo (ManagedShell). An application that was already
//! running keeps the address it had, until it restarts. The address is given back whenever Windows is restored.
use crate::shell;
use std::{collections::HashMap, ffi::c_void, mem, ptr, sync::{atomic::{AtomicIsize, Ordering}, Mutex}};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

/// The side of the picture kept, in pixels.
const SIDE: usize = 32;

/// `ITaskbarList3::SetOverlayIcon`: the window in `wParam`, the icon in `lParam`, none to remove it.
const SET_OVERLAY: u32 = WM_USER + 79;

#[derive(Default)]
struct Pictures { last: u32, of: HashMap<isize, (u32, Option<Vec<u8>>)> }

impl Pictures {
    /// `None`: the window took its badge off, which we keep in mind too.
    fn keep(&mut self, window: isize, picture: Option<Vec<u8>>) {
        // The same picture again keeps its number: the page has it already.
        if self.of.get(&window).is_some_and(|(_, had)| *had == picture) { return }
        self.last += 1;
        self.of.insert(window, (self.last, picture));
    }

    fn latest(&self, windows: &[isize]) -> Option<(u32, &Vec<u8>)> {
        windows.iter().filter_map(|w| self.of.get(w)).filter_map(|(n, p)| Some((*n, p.as_ref()?))).max_by_key(|p| p.0)
    }

    fn number(&self, windows: &[isize]) -> Option<u32> {
        windows.iter().any(|w| self.of.contains_key(w)).then(|| self.latest(windows).map_or(0, |b| b.0))
    }
}

static PICTURES: Mutex<Option<Pictures>> = Mutex::new(None);
static RELAY: AtomicIsize = AtomicIsize::new(0);

fn pictures<T>(f: impl FnOnce(&mut Pictures) -> T) -> T {
    f(PICTURES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default))
}

/// What these windows told us: the number of the badge last drawn on one, 0 once taken off. Nothing if none of
/// them ever spoke to us: it was already running, and only the taskbar knows.
pub fn number(windows: &[isize]) -> Option<u32> { pictures(|p| p.number(windows)) }

/// The picture of its badge, RGBA, 32 × 32.
pub fn picture(windows: &[isize]) -> Option<Vec<u8>> { pictures(|p| p.latest(windows).map(|b| b.1.clone())) }

/// An icon as RGBA. The application destroys it as soon as the call returns.
unsafe fn read(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut info: BITMAPINFO = mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIDE as i32, biHeight: -(SIDE as i32), biPlanes: 1, biBitCount: 32, ..mem::zeroed() };
        let dc = CreateCompatibleDC(ptr::null_mut());
        let mut bits: *mut c_void = ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let before = SelectObject(dc, bmp);
            if DrawIconEx(dc, 0, 0, icon, SIDE as i32, SIDE as i32, 0, ptr::null_mut(), DI_NORMAL) != 0 {
                out = Some(rgba(std::slice::from_raw_parts(bits as *const u8, SIDE * SIDE * 4)));
            }
            SelectObject(dc, before);
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        out
    }
}

/// From BGRA with colours multiplied by the alpha. An old icon has no alpha at all: what it painted is opaque.
fn rgba(bgra: &[u8]) -> Vec<u8> {
    let old = bgra.chunks_exact(4).all(|p| p[3] == 0);
    bgra.chunks_exact(4).flat_map(|p| {
        let a = if old { if p[..3] == [0; 3] { 0 } else { 255 } } else { p[3] };
        let full = |c: u8| if a == 0 { 0 } else { (c as u32 * 255 / a as u32).min(255) as u8 };
        [full(p[2]), full(p[1]), full(p[0]), a]
    }).collect()
}

unsafe extern "system" fn on_message(h: HWND, msg: u32, w: usize, l: isize) -> isize {
    unsafe {
        if !(WM_USER..0x8000).contains(&msg) { return DefWindowProcW(h, msg, w, l) }
        if msg == SET_OVERLAY {
            let picture = if l == 0 { None } else { read(l as HICON) };
            pictures(|p| { p.of.retain(|&window, _| IsWindow(window as HWND) != 0); p.keep(w as isize, picture) });
        }
        // Explorer as it is now: it may have restarted.
        explorer().map_or(0, |(_, list)| SendMessageW(list, msg, w, l))
    }
}

/// The main taskbar of Explorer, and the window in it that these messages are for.
fn explorer() -> Option<(HWND, HWND)> {
    unsafe extern "system" fn each(h: HWND, found: isize) -> i32 {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), name.len() as i32) };
        if String::from_utf16_lossy(&name[..n.max(0) as usize]) != "MSTaskSwWClass" { return 1 }
        unsafe { *(found as *mut HWND) = h };
        0
    }
    let bar = shell::main_bar()?;
    let mut list: HWND = ptr::null_mut();
    unsafe { EnumChildWindows(bar, Some(each), &mut list as *mut _ as isize) };
    (!list.is_null()).then_some((bar, list))
}

fn name(window: HWND, address: HWND) {
    let property = shell::wide("TaskbandHWND");
    unsafe { if GetPropW(window, property.as_ptr()) != address { SetPropW(window, property.as_ptr(), address); } }
}

/// Creates the relay, on the thread that runs the messages of `tray`, our window passing for the taskbar.
pub fn relay(tray: HWND) {
    unsafe {
        let class = shell::wide("IcynookTaskband");
        let own = GetModuleHandleW(ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: own, lpszClassName: class.as_ptr(), ..mem::zeroed() });
        // An ordinary window, never shown.
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), own, ptr::null::<c_void>());
        if h.is_null() { return }
        RELAY.store(h as isize, Ordering::Relaxed);
        name(tray, h);
    }
    hold();
}

/// Names the relay on Explorer's taskbar, again after it restarted. Only while we stand in for it.
pub fn hold() {
    let relay = RELAY.load(Ordering::Relaxed) as HWND;
    if relay.is_null() { return }
    shell::while_active(|| if let Some((bar, _)) = explorer() { name(bar, relay) });
}

/// Gives Explorer its own address back. Harmless if we never took it.
pub fn give_back() {
    if let Some((bar, list)) = explorer() { name(bar, list) }
}

pub fn check_rules() {
    let mut p = Pictures::default();
    p.keep(1, Some(vec![1]));
    p.keep(2, Some(vec![2]));
    p.keep(1, Some(vec![1]));
    assert_eq!(p.number(&[1, 2]), Some(2));
    p.keep(2, None);
    assert_eq!(p.number(&[1, 2]), Some(1));
    // Taken off is not the same as never heard of.
    assert_eq!((p.number(&[2]), p.number(&[3])), (Some(0), None));
    assert_eq!(rgba(&[10, 20, 30, 255, 0, 0, 0, 0]), [30, 20, 10, 255, 0, 0, 0, 0]);
    assert_eq!(rgba(&[10, 20, 30, 0]), [30, 20, 10, 255]);
}
