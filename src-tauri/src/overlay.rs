//! The badges applications draw on their taskbar button, such as Discord's number. Applications send them to the
//! window that the first taskbar names; ours names a relay, which keeps the picture and hands everything over to
//! Explorer unchanged. The way RetroBar and Cairo do it (ManagedShell). An application that was already running
//! keeps the address it had, until it restarts.
use crate::shell;
use std::{collections::HashMap, ffi::c_void, mem, ptr, sync::Mutex};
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
struct Pictures { last: u32, of: HashMap<isize, (u32, Vec<u8>)> }

impl Pictures {
    fn keep(&mut self, window: isize, picture: Option<Vec<u8>>) {
        match picture {
            // The same picture again keeps its number: the page has it already.
            Some(p) if self.of.get(&window).is_none_or(|(_, had)| *had != p) => { self.last += 1; self.of.insert(window, (self.last, p)); }
            Some(_) => {}
            None => { self.of.remove(&window); }
        }
    }

    fn latest(&self, windows: &[isize]) -> Option<&(u32, Vec<u8>)> {
        windows.iter().filter_map(|w| self.of.get(w)).max_by_key(|p| p.0)
    }
}

static PICTURES: Mutex<Option<Pictures>> = Mutex::new(None);

fn pictures<T>(f: impl FnOnce(&mut Pictures) -> T) -> T {
    f(PICTURES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default))
}

/// The number of the badge last drawn on one of these windows, 0 without one.
pub fn number(windows: &[isize]) -> u32 { pictures(|p| p.latest(windows).map_or(0, |b| b.0)) }

/// Its picture, RGBA, 32 × 32.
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
        if msg < WM_USER { return DefWindowProcW(h, msg, w, l) }
        if msg == SET_OVERLAY {
            let picture = if l == 0 { None } else { read(l as HICON) };
            pictures(|p| { p.of.retain(|&window, _| IsWindow(window as HWND) != 0); p.keep(w as isize, picture) });
        }
        // Explorer as it is now: it may have restarted.
        let real = shell::main_bar().map_or(ptr::null_mut(), |bar| GetPropW(bar, shell::wide("TaskbandHWND").as_ptr()) as HWND);
        if real.is_null() { 0 } else { SendMessageW(real, msg, w, l) }
    }
}

/// Makes `tray`, our window passing for the taskbar, name the relay. On the thread that runs its messages.
/// Once we quit, the relay is gone and applications ask the taskbar of Windows again.
pub fn relay(tray: HWND) {
    unsafe {
        let class = shell::wide("IcynookTaskband");
        let own = GetModuleHandleW(ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: own, lpszClassName: class.as_ptr(), ..mem::zeroed() });
        let h = CreateWindowExW(0, class.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, ptr::null_mut(), own, ptr::null::<c_void>());
        if !h.is_null() { SetPropW(tray, shell::wide("TaskbandHWND").as_ptr(), h); }
    }
}

pub fn check_rules() {
    let mut p = Pictures::default();
    p.keep(1, Some(vec![1]));
    p.keep(2, Some(vec![2]));
    p.keep(1, Some(vec![1]));
    assert_eq!(p.latest(&[1, 2]).map(|b| b.0), Some(2));
    p.keep(2, None);
    assert_eq!(p.latest(&[1, 2]).map(|b| b.0), Some(1));
    assert!(p.latest(&[3]).is_none());
    assert_eq!(rgba(&[10, 20, 30, 255, 0, 0, 0, 0]), [30, 20, 10, 255, 0, 0, 0, 0]);
    assert_eq!(rgba(&[10, 20, 30, 0]), [30, 20, 10, 255]);
}
