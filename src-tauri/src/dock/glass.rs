//! The glass: native windows under the icons. Windows blurs what is behind,
//! and the compositor cuts genuine rounded corners.
use crate::shell::{self, wide};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    mem, ptr,
    sync::{atomic::{AtomicBool, Ordering}, Once},
};
use windows::{
    core::{Interface, Result},
    System::DispatcherQueueController,
    UI::{
        Color,
        Composition::{CompositionColorBrush, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, RectangleClip},
    },
    Win32::{
        Foundation::HWND,
        Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DispatcherQueueOptions,
            DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
        },
    },
};
use windows_numerics::Vector2;
use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::{Shell::{DefSubclassProc, SetWindowSubclass}, WindowsAndMessaging::*}};

/// `drawn`: what it was last given, not to give it again: while the mouse glides over the dock, only the pane
/// under the name of an icon moves, and the page sends them all at every frame.
struct Sheet { hwnd: *mut c_void, root: ContainerVisual, clip: RectangleClip, tint: CompositionColorBrush, _target: DesktopWindowTarget, drawn: Option<Drawn> }

/// Corners, opacity and theme: what a window cannot be asked. Its place and its order are read from Windows.
type Drawn = ([f32; 4], f32, bool);

/// The glass panes of a window: one for the dock, one per island and per menu for the bar.
/// Each has its own window, so that clicks go through between them. The first always exists: it carries the reserved space.
struct Glass { panes: Vec<Sheet>, shown: bool, dark: bool }

/// What the page asks for: left, top, width, height; corner radii, clockwise from top left; opacity, 0 for no glass.
#[derive(serde::Deserialize)]
pub struct Pane { rect: [i32; 4], corners: [f32; 4], opacity: f32 }

/// A screen was plugged, unplugged or changed.
pub static SCREENS_CHANGED: AtomicBool = AtomicBool::new(false);

/// We are moving a pane ourselves: the only time it may change place among the windows.
static PLACING: AtomicBool = AtomicBool::new(false);

// The compositor belongs to the main thread: everything goes through it.
thread_local! {
    static ENGINE: RefCell<Option<(DispatcherQueueController, Compositor)>> = const { RefCell::new(None) };
    static ALL: RefCell<HashMap<String, Glass>> = RefCell::default();
}

fn compositor() -> Result<Compositor> {
    ENGINE.with_borrow_mut(|e| {
        if let Some((_, c)) = e { return Ok(c.clone()) }
        let queue = unsafe {
            CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: mem::size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?
        };
        let c = Compositor::new()?;
        *e = Some((queue, c.clone()));
        Ok(c)
    })
}

/// Windows is shutting down or the session is closing: give the taskbar back before leaving,
/// otherwise Windows would remember auto-hide.
unsafe extern "system" fn on_message(h: *mut c_void, msg: u32, w: usize, l: isize) -> isize {
    // A click on the bare glass must not bring it forward: it would cover the icons and blur them away.
    if msg == WM_MOUSEACTIVATE { return MA_NOACTIVATE as isize }
    if msg == WM_WINDOWPOSCHANGING && !PLACING.load(Ordering::Relaxed) { unsafe { (*(l as *mut WINDOWPOS)).flags |= SWP_NOZORDER } }
    if msg == WM_DISPLAYCHANGE { SCREENS_CHANGED.store(true, Ordering::Relaxed); }
    if msg == WM_ENDSESSION && w != 0 { let _ = shell::restore(); }
    unsafe { DefWindowProcW(h, msg, w, l) }
}

/// Our surfaces have no title bar nor border, but tauri keeps those styles on them, and puts them back at each change:
/// Windows then sometimes draws a frame around the dock when it moves. Taken away for good, whoever asks for them.
/// Without a style of its own a window still gets a title bar when it becomes active, hence WS_POPUP. As a tool window,
/// it runs in the background for Windows: neither in Alt+Tab nor among the applications of Task Manager.
pub fn frameless(h: *mut c_void) {
    const FRAME: u32 = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
    unsafe extern "system" fn on_style(h: *mut c_void, msg: u32, w: usize, l: isize, _: usize, _: usize) -> isize {
        if msg == WM_STYLECHANGING {
            let new = unsafe { &mut (*(l as *mut STYLESTRUCT)).styleNew };
            *new = if w as i32 == GWL_STYLE { *new & !FRAME | WS_POPUP } else { *new & !WS_EX_APPWINDOW | WS_EX_TOOLWINDOW };
        }
        // Never let Windows draw a frame: a white bar across the screen has been seen. -1 means "activate, do not draw".
        if msg == WM_NCPAINT { return 0 }
        unsafe { DefSubclassProc(h, msg, w, if msg == WM_NCACTIVATE { -1 } else { l }) }
    }
    unsafe {
        SetWindowSubclass(h, Some(on_style), 1, 0);
        for which in [GWL_STYLE, GWL_EXSTYLE] { SetWindowLongPtrW(h, which, GetWindowLongPtrW(h, which)); }
        SetWindowPos(h, ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// Shows or hides a glass without moving it.
pub fn show(label: &str, on: bool) {
    ALL.with_borrow_mut(|a| if let Some(g) = a.get_mut(label) {
        // Unused panes are one pixel wide, off screen.
        g.shown = on;
        PLACING.store(true, Ordering::Relaxed);
        for p in &g.panes { unsafe { ShowWindow(p.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) }; }
        PLACING.store(false, Ordering::Relaxed);
    });
}

pub fn hwnd(label: &str) -> Option<*mut c_void> {
    ALL.with_borrow(|a| a.get(label).and_then(|g| g.panes.first()).map(|p| p.hwnd))
}

pub fn remove(label: &str) {
    let Some(g) = ALL.with_borrow_mut(|a| a.remove(label)) else { return };
    for (i, p) in g.panes.iter().enumerate() {
        if i == 0 { shell::release(p.hwnd) }
        unsafe { DestroyWindow(p.hwnd) };
    }
}

fn is_at(hwnd: *mut c_void, [x, y, w, h]: [i32; 4]) -> bool {
    let mut r = unsafe { mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut r) != 0 && [r.left, r.top, r.right - r.left, r.bottom - r.top] == [x, y, w, h] }
}

fn color(opacity: f32, dark: bool) -> Color {
    let (r, g, b) = if dark { (31, 30, 39) } else { (244, 246, 251) };
    Color { A: (opacity.clamp(0.0, 1.0) * 255.0) as u8, R: r, G: g, B: b }
}

/// Creates the glass of a window if it does not exist. Its place and tint then come from the page.
pub fn prepare(label: &str, dark: bool) -> Result<()> {
    if hwnd(label).is_none() {
        let p = create()?;
        ALL.with_borrow_mut(|a| a.insert(label.into(), Glass { panes: vec![p], shown: false, dark }));
    }
    ALL.with_borrow_mut(|a| if let Some(g) = a.get_mut(label) { g.dark = dark });
    Ok(())
}

fn create() -> Result<Sheet> {
    static CLASS: Once = Once::new();
    let name = wide("IcynookGlass");
    let hwnd = unsafe {
        let inst = GetModuleHandleW(ptr::null());
        CLASS.call_once(|| {
            let mut c: WNDCLASSW = mem::zeroed();
            c.lpfnWndProc = Some(on_message);
            c.hInstance = inst;
            c.lpszClassName = name.as_ptr();
            RegisterClassW(&c);
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOREDIRECTIONBITMAP,
            name.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 1, 1,
            ptr::null_mut(), ptr::null_mut(), inst, ptr::null(),
        )
    };
    let c = compositor()?;
    let on: i32 = 1;
    unsafe { DwmSetWindowAttribute(HWND(hwnd), DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4)? };
    let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(HWND(hwnd), false)? };
    let full = Vector2 { X: 1.0, Y: 1.0 };
    let root = c.CreateContainerVisual()?;
    let blur = c.CreateSpriteVisual()?;
    blur.SetRelativeSizeAdjustment(full)?;
    blur.SetBrush(&c.CreateHostBackdropBrush()?)?;
    let tint = c.CreateColorBrushWithColor(color(0.3, false))?;
    let veil = c.CreateSpriteVisual()?;
    veil.SetRelativeSizeAdjustment(full)?;
    veil.SetBrush(&tint)?;
    root.Children()?.InsertAtBottom(&blur)?;
    root.Children()?.InsertAtTop(&veil)?;
    let clip = c.CreateRectangleClip()?;
    root.SetClip(&clip)?;
    target.SetRoot(&root)?;
    Ok(Sheet { hwnd, root, clip, tint, _target: target, drawn: None })
}

/// Places the panes right under the `icons` window, whose corner is at `at`. `below`: another window to
/// keep between the two.
pub fn place(label: &str, icons: isize, below: Option<isize>, at: (i32, i32), want: &[Pane]) -> Result<()> {
    PLACING.store(true, Ordering::Relaxed);
    let placed = arrange(label, icons, below, at, want);
    PLACING.store(false, Ordering::Relaxed);
    placed
}

fn arrange(label: &str, icons: isize, below: Option<isize>, at: (i32, i32), want: &[Pane]) -> Result<()> {
    if let Some(b) = below.filter(|&b| unsafe { GetWindow(icons as _, GW_HWNDNEXT) } != b as _) { unsafe { SetWindowPos(b as _, icons as _, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }; }
    let icons = below.unwrap_or(icons);
    ALL.with_borrow_mut(|a| {
        // The dock and the bar both put their panes right under the dock: glass between two of them is in order.
        let glass: Vec<_> = a.values().flat_map(|g| g.panes.iter().map(|p| p.hwnd)).collect();
        let Some(g) = a.get_mut(label) else { return Ok(()) };
        while g.panes.len() < want.len() { g.panes.push(create()?) }
        // All still right under the icons, with no other window slipped in between?
        let next = |&h: &*mut c_void| Some(unsafe { GetWindow(h, GW_HWNDNEXT) });
        let under: Vec<_> = std::iter::successors(next(&(icons as _)), next).take_while(|h| glass.contains(h)).collect();
        let in_order = g.panes.iter().all(|p| under.contains(&p.hwnd));
        for (i, p) in g.panes.iter_mut().enumerate() {
            let show = if g.shown { SWP_SHOWWINDOW } else { 0 };
            let want = want.get(i).filter(|m| m.opacity > 0.0 && m.rect[2] > 0 && m.rect[3] > 0);
            let [x, y, w, h] = want.map_or([-32000, -32000, 1, 1], |m| [at.0 + m.rect[0], at.1 + m.rect[1], m.rect[2], m.rect[3]]);
            let now = want.map(|m| (m.corners, m.opacity, g.dark));
            // Nothing new for this one: leave it alone.
            if in_order && p.drawn == now && is_at(p.hwnd, [x, y, w, h]) && (want.is_none() || (unsafe { IsWindowVisible(p.hwnd) } != 0) == g.shown) { continue }
            p.drawn = None; // stays so if one of the calls below fails
            let Some(m) = want else {
                unsafe { SetWindowPos(p.hwnd, icons as _, x, y, w, h, SWP_NOACTIVATE) };
                continue;
            };
            let (mw, mh) = (w as f32, h as f32);
            p.tint.SetColor(color(m.opacity, g.dark))?;
            p.root.SetSize(Vector2 { X: mw, Y: mh })?;
            p.clip.SetRight(mw)?;
            p.clip.SetBottom(mh)?;
            let r = m.corners.map(|c| Vector2 { X: c, Y: c });
            p.clip.SetTopLeftRadius(r[0])?;
            p.clip.SetTopRightRadius(r[1])?;
            p.clip.SetBottomRightRadius(r[2])?;
            p.clip.SetBottomLeftRadius(r[3])?;
            unsafe { SetWindowPos(p.hwnd, icons as _, x, y, w, h, SWP_NOACTIVATE | show) };
            p.drawn = now;
        }
        Ok(())
    })
}
