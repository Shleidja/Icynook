//! Les applications : fenêtres ouvertes, icônes, lancement.
use crate::{config::Pin, shell};
use std::{ffi::c_void, fs, mem, path::Path};
use windows::{
    core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, SIZE, TRUE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, MonitorFromWindow, ReleaseDC, BITMAP, BITMAPINFO,
                BITMAPINFOHEADER, DIB_RGB_COLORS, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
            },
        },
        Storage::{EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription}, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ},
            Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Shell::{
                IShellItem2, IShellItemImageFactory, IShellLinkW, PropertiesSystem::IPropertyStore, SHCreateItemFromParsingName, ShellExecuteW,
                ShellLink, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Win { pub hwnd: isize, pub exe: String, pub ecran: String, pub plein: bool, pub reduite: bool }

/// À appeler sur tout fil qui parle au shell. Sans effet si c'est déjà fait.
pub fn com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

/// Ce qui identifie l'application d'un processus : son nom de paquet s'il vient du Store, sinon son chemin.
fn app_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut id, mut n) = ([0u16; 512], 512u32);
        let packaged = GetApplicationUserModelId(p, &mut n, Some(PWSTR(id.as_mut_ptr()))).is_ok();
        let r = if packaged {
            Some(format!("shell:AppsFolder\\{}", text(&id)))
        } else {
            let (mut path, mut n) = ([0u16; 1024], 1024u32);
            QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).ok().map(|_| text(&path))
        };
        let _ = CloseHandle(p);
        r
    }
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Les applications du Store vivent dans une fenêtre hôte : la vraie est à l'intérieur.
fn hosted_pid(host: HWND) -> Option<u32> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let (own, found) = unsafe { &mut *(l.0 as *mut (u32, Option<u32>)) };
        let pid = pid_of(h);
        if pid != *own { *found = Some(pid); return BOOL(0) }
        TRUE
    }
    let mut data = (pid_of(host), None);
    let _ = unsafe { EnumChildWindows(Some(host), Some(each), LPARAM(&mut data as *mut _ as isize)) };
    data.1
}

/// Celles que la barre des tâches montrerait.
fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 { return false }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW) {
            if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) { return false }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false }
        }
        let mut cloaked = 0u32; // fenêtre d'un autre bureau virtuel, ou application en veille
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        cloaked == 0
    }
}

/// Nom de l'écran (\\.\DISPLAY1) où se trouve la fenêtre, et si elle le remplit entièrement.
fn screen_of(h: HWND) -> (String, bool) {
    unsafe {
        let mut m = MONITORINFOEXW::default();
        m.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m as *mut _ as *mut MONITORINFO);
        let mut r = Default::default();
        let _ = GetWindowRect(h, &mut r);
        let s = m.monitorInfo.rcMonitor;
        let covers = r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom;
        // Une fenêtre simplement agrandie n'est pas du plein écran.
        (text(&m.szDevice), covers && !IsZoomed(h).as_bool())
    }
}

/// Fenêtres ouvertes, de la plus récente à la plus ancienne.
pub fn windows() -> Vec<Win> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        if is_app_window(h) { unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) } }
        TRUE
    }
    let mut found: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut _ as isize)) };
    let me = std::process::id();
    found.into_iter().filter(|&h| pid_of(h) != me).filter_map(|h| {
        let mut exe = app_of(pid_of(h))?;
        if exe.to_lowercase().ends_with("\\applicationframehost.exe") { exe = app_of(hosted_pid(h)?)? }
        let (ecran, plein) = screen_of(h);
        Some(Win { hwnd: h.0 as isize, exe, ecran, plein, reduite: unsafe { IsIconic(h) }.as_bool() })
    }).collect()
}

/// Coin haut gauche d'une fenêtre.
pub fn corner(h: isize) -> Option<(i32, i32)> {
    let mut r = Default::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok().map(|_| (r.left, r.top))
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// La fenêtre `exe` appartient-elle à l'application épinglée `pin` ?
/// Même chemin, ou dossier de l'épingle : Discord et GitHub Desktop changent de sous-dossier à chaque version.
pub fn same_app(pin: &str, exe: &str) -> bool {
    let (pin, exe) = (pin.to_lowercase(), exe.to_lowercase());
    if pin == exe { return true }
    if pin.is_empty() || pin.starts_with("shell:") || exe.starts_with("shell:") { return false }
    let Some(dir) = Path::new(&pin).parent().and_then(Path::to_str) else { return false };
    // Dossiers partagés par plusieurs applications : le voisinage n'y prouve rien.
    let depth = dir.split('\\').count();
    if depth < 3 || dir.starts_with("c:\\windows") { return false }
    // Les jeux Steam sont rangés sous Steam, mais ce sont d'autres applications.
    exe.strip_prefix(&format!("{dir}\\")).is_some_and(|rest| !rest.starts_with("steamapps\\"))
}

fn item(path: &str) -> windows::core::Result<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

pub unsafe fn take(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0 as _)) };
    s.filter(|s| !s.trim().is_empty())
}

pub fn name_of(exe: &str) -> String {
    let fallback = || Path::new(exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(i) = item(exe) else { return fallback() };
    unsafe {
        let described = if exe.starts_with("shell:") { None } else { i.GetString(&PKEY_FileDescription).ok().and_then(|p| take(p)).filter(|n| n != "Electron") };
        described.or_else(|| if exe.starts_with("shell:") { i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|p| take(p)) } else { None })
            .unwrap_or_else(fallback)
    }
}

/// Le lanceur stable d'une application rangée dans un sous-dossier de version (`app-1.2.3`),
/// ou celui de Steam, dont la fenêtre appartient à un programme annexe.
pub fn stable_exe(exe: &str) -> String {
    if let Some(i) = exe.to_lowercase().find("\\bin\\cef\\").filter(|_| exe.to_lowercase().ends_with("\\steamwebhelper.exe")) {
        return format!("{}\\steam.exe", &exe[..i]);
    }
    let p = Path::new(exe);
    let stub = p.parent().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("app-")))
        .and_then(Path::parent).zip(p.file_name()).map(|(d, f)| d.join(f));
    stub.filter(|s| s.exists()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| exe.into())
}

/// Cible d'un raccourci. Celui de l'Explorateur n'a pas de chemin, seulement un identifiant.
fn link_target(lnk: &Path) -> windows::core::Result<String> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(lnk), STGM_READ)?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0)?;
        let path = text(&buf);
        if !path.is_empty() { return Ok(path) }
        let id = link.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID)?.to_string();
        Ok(if id == "Microsoft.Windows.Explorer" { r"C:\Windows\explorer.exe".into() } else { format!("shell:AppsFolder\\{id}") })
    }
}

/// Reprend les raccourcis de la barre des tâches. On les copie : les détacher de Windows ne doit rien casser ici.
pub fn taskbar_pins() -> Vec<Pin> {
    com();
    let (Some(roaming), Ok(dir)) = (std::env::var_os("APPDATA"), shell::data_dir()) else { return vec![] };
    let from = Path::new(&roaming).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let to = dir.join("raccourcis");
    let _ = fs::create_dir_all(&to);
    let mut pins: Vec<Pin> = fs::read_dir(from).into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|p| {
            let exe = link_target(&p).ok()?;
            let copy = to.join(p.file_name()?);
            fs::copy(&p, &copy).ok()?;
            let nom = if exe.to_lowercase().ends_with("\\explorer.exe") { "Explorateur".into() } else { p.file_stem()?.to_string_lossy().replace('\u{2024}', ".") };
            Some(Pin { nom, lancer: copy.to_string_lossy().into_owned(), exe })
        }).collect();
    pins.sort_by_key(|p| (p.nom != "Explorateur", p.nom.to_lowercase()));
    pins
}

pub fn launch(target: &str) -> Result<(), String> {
    com();
    let r = unsafe { ShellExecuteW(None, windows::core::w!("open"), &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("ouverture impossible (code {})", r.0 as isize)) }
}

fn hwnd(h: isize) -> HWND { HWND(h as *mut c_void) }

pub fn focus(h: isize) {
    let h = hwnd(h);
    unsafe {
        if IsIconic(h).as_bool() { let _ = ShowWindowAsync(h, SW_RESTORE); }
        let _ = SetForegroundWindow(h);
        let front = GetForegroundWindow();
        if front == h { return }
        // Le clic est arrivé dans le processus de la page, pas dans le nôtre : Windows peut refuser.
        // On se rattache alors un instant à la fenêtre qui a la main.
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, None));
        if AttachThreadInput(me, other, true).as_bool() {
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, other, false);
        }
    }
}

pub fn minimize(h: isize) { let _ = unsafe { ShowWindowAsync(hwnd(h), SW_MINIMIZE) }; }

pub fn is_maximized(h: isize) -> bool { unsafe { IsZoomed(hwnd(h)) }.as_bool() }

pub fn toggle_maximize(h: isize) {
    let _ = unsafe { ShowWindowAsync(hwnd(h), if is_maximized(h) { SW_RESTORE } else { SW_MAXIMIZE }) };
}

/// Comme la croix de la fenêtre : l'application peut encore demander d'enregistrer.
pub fn close(h: isize) { let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) }; }

pub const ICON: i32 = 128;

/// L'icône telle que Windows la dessine, en RVBA, `ICON` × `ICON`.
pub fn icon(target: &str) -> windows::core::Result<Vec<u8>> {
    com();
    unsafe {
        let source = item(target)?.cast::<IShellItemImageFactory>()?;
        let get = || source.GetImage(SIZE { cx: ICON, cy: ICON }, SIIGBF_ICONONLY);
        // Windows répond parfois « pas encore prêt » quand les deux docks demandent la même icône.
        let mut bmp = get();
        for _ in 0..5 { if bmp.is_ok() { break } std::thread::sleep(std::time::Duration::from_millis(80)); bmp = get(); }
        let bmp = bmp?;
        let mut info = BITMAP::default();
        GetObjectW(bmp.into(), mem::size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut c_void));
        let (w, h) = (info.bmWidth.min(ICON), info.bmHeight.min(ICON));
        let mut head = BITMAPINFO::default();
        head.bmiHeader = BITMAPINFOHEADER { biSize: mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: info.bmWidth, biHeight: -info.bmHeight, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut raw = vec![0u8; (info.bmWidth * info.bmHeight * 4) as usize];
        let dc = GetDC(None);
        GetDIBits(dc, bmp, 0, info.bmHeight as u32, Some(raw.as_mut_ptr() as _), &mut head, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        let mut out = vec![0u8; (ICON * ICON * 4) as usize];
        for y in 0..h { for x in 0..w {
            let (s, d) = (((y * info.bmWidth + x) * 4) as usize, ((y * ICON + x) * 4) as usize);
            let a = raw[s + 3] as u32;
            if a == 0 { continue }
            // Windows donne BVRA avec couleurs déjà multipliées par la transparence.
            let un = |c: u8| (c as u32 * 255 / a).min(255) as u8;
            out[d..d + 4].copy_from_slice(&[un(raw[s + 2]), un(raw[s + 1]), un(raw[s]), a as u8]);
        } }
        Ok(out)
    }
}
