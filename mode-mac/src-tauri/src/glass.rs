//! Le verre : une fenêtre native sous les icônes. Windows floute ce qui est derrière,
//! et la composition découpe de vrais coins arrondis.
use crate::shell::{self, wide};
use std::{cell::RefCell, collections::HashMap, ffi::c_void, mem, ptr, sync::Once};
use windows::{
    core::{Interface, Result},
    System::DispatcherQueueController,
    UI::{
        Color,
        Composition::{Compositor, ContainerVisual, Desktop::DesktopWindowTarget, RectangleClip},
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
use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};

struct Glass { hwnd: *mut c_void, root: ContainerVisual, clip: RectangleClip, _target: DesktopWindowTarget }

// La composition appartient au fil principal : tout passe par lui.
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

/// Windows s'éteint ou la session se ferme : on rend la barre avant de partir,
/// sinon Windows retiendrait le masquage automatique.
unsafe extern "system" fn on_message(h: *mut c_void, msg: u32, w: usize, l: isize) -> isize {
    if msg == WM_ENDSESSION && w != 0 { let _ = shell::restore(); }
    unsafe { DefWindowProcW(h, msg, w, l) }
}

/// Affiche ou masque tous les verres, sans changer leur place.
pub fn show(on: bool) {
    ALL.with_borrow(|a| for g in a.values() {
        unsafe { ShowWindow(g.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    });
}

/// `opacity` : 0 à 1, l'« opacité du verre » des réglages.
pub fn create(label: &str, opacity: f32, radius: f32) -> Result<()> {
    static CLASS: Once = Once::new();
    let name = wide("ModeMacVerre");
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
    let tint = c.CreateSpriteVisual()?;
    tint.SetRelativeSizeAdjustment(full)?;
    tint.SetBrush(&c.CreateColorBrushWithColor(Color { A: (opacity.clamp(0.0, 1.0) * 255.0) as u8, R: 244, G: 242, B: 250 })?)?;
    root.Children()?.InsertAtBottom(&blur)?;
    root.Children()?.InsertAtTop(&tint)?;
    let clip = c.CreateRectangleClip()?;
    let r = Vector2 { X: radius, Y: radius };
    clip.SetTopLeftRadius(r)?;
    clip.SetTopRightRadius(r)?;
    clip.SetBottomLeftRadius(r)?;
    clip.SetBottomRightRadius(r)?;
    root.SetClip(&clip)?;
    target.SetRoot(&root)?;
    ALL.with_borrow_mut(|a| a.insert(label.into(), Glass { hwnd, root, clip, _target: target }));
    Ok(())
}

/// Place le verre juste sous la fenêtre des icônes.
pub fn place(label: &str, icons: isize, x: i32, y: i32, w: i32, h: i32) -> Result<()> {
    ALL.with_borrow(|a| {
        let Some(g) = a.get(label) else { return Ok(()) };
        g.root.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
        g.clip.SetRight(w as f32)?;
        g.clip.SetBottom(h as f32)?;
        unsafe { SetWindowPos(g.hwnd, icons as _, x, y, w, h, SWP_NOACTIVATE | if shell::is_active() { SWP_SHOWWINDOW } else { 0 }) };
        Ok(())
    })
}
