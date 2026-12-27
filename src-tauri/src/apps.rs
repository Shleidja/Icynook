//! Applications: open windows, icons, launching.
use crate::{config::Pin, settings, shell};
use std::{collections::{hash_map::DefaultHasher, HashMap}, ffi::c_void, fs, hash::{Hash, Hasher}, io, mem, path::{Path, PathBuf}, sync::OnceLock};
use windows::{
    core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, RECT, SIZE, TRUE, WPARAM},
        Graphics::{
            Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
            Gdi::{
                DeleteObject, GetDC, GetDIBits, GetMonitorInfoW, GetObjectW, MonitorFromWindow, ReleaseDC, BITMAP, BITMAPINFO,
                BITMAPINFOHEADER, DIB_RGB_COLORS, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
            },
        },
        Storage::{EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription}, Packaging::Appx::GetApplicationUserModelId},
        System::{
            Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, IServiceProvider, CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ},
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS}, ProcessStatus::EnumProcesses, Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION}, Variant::VARIANT,
        },
        UI::{
            Shell::{
                FileOpenDialog, IFileOpenDialog, SHEmptyRecycleBinW, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH, SHCreateItemFromIDList, SIGDN_DESKTOPABSOLUTEPARSING, IFolderView, IPersistFolder2, IShellBrowser, IShellWindows, SID_STopLevelBrowser, ShellWindows, IShellItem2, IShellItemImageFactory, IShellLinkW, PropertiesSystem::IPropertyStore, SHCreateItemFromParsingName, ShellExecuteW,
                ShellLink, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY,
            },
            WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Debug, PartialEq)]
pub struct Win { pub hwnd: isize, pub exe: String, pub screen: String, pub full: bool, pub minimized: bool }

/// Call on every thread that talks to the shell. No effect if already done.
pub fn com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// For the thread that reads the folders: File Explorer refuses to give its tabs to the other kind.
pub fn com_apart() {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
}

fn text(buf: &[u16]) -> String {
    String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())])
}

fn path_of(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut path, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).ok().map(|_| text(&path));
        let _ = CloseHandle(p);
        r
    }
}

/// Running applications that have an icon near the clock of Windows, without Windows itself.
// ponytail: Windows remembers every icon ever shown, not the ones there now. An application running without its icon shows too.
pub fn tray() -> Vec<String> {
    const LIST: &str = r"Control Panel\NotifyIconSettings";
    let mut pids = [0u32; 4096];
    let mut size = 0;
    if unsafe { EnumProcesses(pids.as_mut_ptr(), mem::size_of_val(&pids) as u32, &mut size) }.is_err() { return vec![] }
    let running: HashMap<String, u32> = pids[..size as usize / 4].iter().filter_map(|&p| Some((path_of(p)?.to_lowercase(), p))).collect();
    let me = path_of(std::process::id()).unwrap_or_default().to_lowercase();
    let mut found: Vec<String> = settings::subkeys(LIST).iter().filter_map(|k| {
        let bytes = settings::read(&format!("{LIST}\\{k}"), "ExecutablePath", settings::TEXT)?;
        let known = text(&bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>()).to_lowercase();
        // "{known folder}\\rest": the end is enough to recognise it.
        let end = known.strip_prefix('{').and_then(|k| k.split_once('}')).map(|(_, rest)| rest);
        let (path, &pid) = match end { Some(rest) => running.iter().find(|(p, _)| p.ends_with(rest))?, None => running.get_key_value(&known)? };
        if path.starts_with("c:\\windows\\") || *path == me { return None }
        Some(stable_exe(&app_of(pid)?))
    }).collect();
    found.sort();
    found.dedup();
    found
}

/// What identifies the application of a process: its package name if it comes from the Store, its path otherwise.
pub fn app_of(pid: u32) -> Option<String> {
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

/// The application behind a process. WebView2 shows the pages of others: it is the one that started it.
// ponytail: Windows may give the number of a parent that quit to another process. Compare their start times if it ever shows.
pub fn host_of(pid: u32) -> Option<String> {
    const WEB: &str = "msedgewebview2.exe";
    let own = app_of(pid)?;
    if !own.to_lowercase().ends_with(WEB) { return Some(own) }
    let mut parents = HashMap::new();
    unsafe {
        let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Some(own) };
        let mut e = PROCESSENTRY32W { dwSize: mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(all, &mut e).is_ok();
        while more {
            parents.insert(e.th32ProcessID, (e.th32ParentProcessID, text(&e.szExeFile).eq_ignore_ascii_case(WEB)));
            more = Process32NextW(all, &mut e).is_ok();
        }
        let _ = CloseHandle(all);
    }
    let mut at = pid;
    while let Some((parent, true)) = parents.remove(&at) { at = parent }
    app_of(at).or(Some(own))
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

/// Store applications live in a host window: the real one is inside.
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

/// The ones the taskbar would show.
fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 { return false }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
        if !ex.contains(WS_EX_APPWINDOW) {
            if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) { return false }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false }
        }
        let mut cloaked = 0u32; // window of another virtual desktop, or suspended application
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut c_void, 4);
        cloaked == 0
    }
}

/// Name of the screen (\\.\DISPLAY1) the window is on, and whether it covers it entirely.
fn screen_of(h: HWND) -> (String, bool) {
    unsafe {
        let mut m = MONITORINFOEXW::default();
        m.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m as *mut _ as *mut MONITORINFO);
        let mut r = Default::default();
        let _ = GetWindowRect(h, &mut r);
        let s = m.monitorInfo.rcMonitor;
        let covers = r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom;
        let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
        (text(&m.szDevice), covers && full_screen(IsZoomed(h).as_bool(), style))
    }
}

/// A merely maximised window is not full screen, even when it covers the screen. A browser showing a video
/// in full screen may still say it is maximised, but it has dropped its title bar and its resizing frame.
fn full_screen(maximized: bool, style: WINDOW_STYLE) -> bool {
    !maximized || (!style.contains(WS_CAPTION) && !style.contains(WS_THICKFRAME))
}

/// Windows own surfaces that may be as large as the screen: desktop, task view, start menu, search, panels.
const SHELL_HOSTS: [&str; 6] = ["explorer.exe", "searchhost.exe", "searchapp.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "shellhost.exe"];

/// Where the window in front is, if it is full screen. It may not be in `windows()`: the editor of a
/// screenshot tool has no button in the taskbar, and one window covers several screens. Left, top, right, bottom.
pub fn full_front(front: isize) -> Option<(i32, i32, i32, i32)> {
    if front == 0 { return None }
    let h = hwnd(front);
    let pid = pid_of(h);
    if pid == std::process::id() { return None }
    let exe = app_of(pid).unwrap_or_default().to_lowercase();
    if SHELL_HOSTS.iter().any(|s| exe.rsplit('\\').next() == Some(*s)) { return None }
    unsafe {
        if !IsWindowVisible(h).as_bool() || WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32).contains(WS_EX_TRANSPARENT) { return None }
        let mut r = Default::default();
        GetWindowRect(h, &mut r).ok()?;
        full_screen(IsZoomed(h).as_bool(), WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32)).then_some((r.left, r.top, r.right, r.bottom))
    }
}

/// Does a window (left, top, right, bottom) cover a whole screen (left, top, width, height)?
pub fn covers_screen(window: (i32, i32, i32, i32), screen: (i32, i32, i32, i32)) -> bool {
    window.0 <= screen.0 && window.1 <= screen.1 && window.2 >= screen.0 + screen.2 && window.3 >= screen.1 + screen.3
}

/// Open windows, most recent first.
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
        let (screen, full) = screen_of(h);
        Some(Win { hwnd: h.0 as isize, exe, screen, full, minimized: unsafe { IsIconic(h) }.as_bool() })
    }).collect()
}

/// Top left corner of a window.
pub fn corner(h: isize) -> Option<(i32, i32)> {
    let mut r = Default::default();
    unsafe { GetWindowRect(hwnd(h), &mut r) }.ok().map(|_| (r.left, r.top))
}

/// The window in front, if any: Windows may still name one that was just minimised.
pub fn foreground() -> isize {
    unsafe { let h = GetForegroundWindow(); if IsIconic(h).as_bool() { 0 } else { h.0 as isize } }
}

/// Does the window of `exe` belong to the pinned application `pin`?
/// Same path, or a subfolder of the pin: Discord and GitHub Desktop change subfolder with every version.
/// A program right next to it is another application, as Word and Excel are.
pub fn same_app(pin: &str, exe: &str) -> bool {
    let (pin, exe) = (pin.to_lowercase(), exe.to_lowercase());
    if pin == exe { return true }
    if !pin.ends_with(".exe") { return false }
    let Some(dir) = Path::new(&pin).parent().and_then(Path::to_str) else { return false };
    // Folders shared by several applications: being neighbours proves nothing there.
    let depth = dir.split('\\').count();
    if depth < 3 || dir.starts_with("c:\\windows") || ["\\desktop", "\\downloads", "\\documents"].iter().any(|d| dir.ends_with(d)) { return false }
    let Some(rest) = exe.strip_prefix(&format!("{dir}\\")) else { return false };
    // Steam games live under Steam, but they are other applications.
    if rest.contains('\\') { return !rest.starts_with("steamapps\\") }
    // soffice.bin holds the windows of LibreOffice.
    let (Some(name), Some(own)) = (rest.strip_suffix(".exe"), Path::new(&pin).file_stem().and_then(|s| s.to_str())) else { return true };
    // "Battle.net Launcher.exe" opens "Battle.net.exe", and blender-launcher.exe opens blender.exe. Others chose two names.
    own.strip_suffix("launcher").is_some_and(|s| s.trim_end_matches([' ', '-', '_']) == name)
        || [("ealauncher", "eadesktop"), ("ubisoftconnect", "upc"), ("launcherpatcher", "launcher"), ("launcher", "opera")].contains(&(own, name))
}

/// The pin a window belongs to: the program itself first. One window never counts under two icons.
pub fn owner(pins: &[&Pin], exe: &str) -> Option<usize> {
    let first = |test: &dyn Fn(&str) -> bool| pins.iter().position(|p| test(&p.exe));
    // A web application is pinned as chrome_proxy.exe, and the browser itself shows its window. Last: the browser may be pinned too.
    let window = exe.to_lowercase();
    let proxy = |p: &str| {
        let p = p.to_lowercase();
        p.strip_suffix("_proxy.exe").is_some_and(|own| window.strip_suffix(".exe") == Some(own))
            || [("chrome_proxy.exe", "brave.exe"), ("private_browsing.exe", "firefox.exe")].iter().any(|(from, to)| p.strip_suffix(from).is_some_and(|dir| window.strip_prefix(dir) == Some(*to)))
    };
    first(&|p| p.eq_ignore_ascii_case(exe)).or_else(|| first(&|p| same_app(p, exe))).or_else(|| first(&proxy))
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

/// The name of a folder as Explorer shows it, in the Windows language.
pub fn folder_name(path: &str) -> String {
    com();
    item(path).ok().and_then(|i| unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(|p| take(p)) }).unwrap_or_else(|| path.rsplit('\\').next().unwrap_or(path).into())
}

/// Windows asks for confirmation itself.
pub fn empty_trash() { let _ = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) }; }

/// The Windows folder picker. Nothing if cancelled.
pub fn pick_folder() -> Option<String> {
    com();
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.Show(None).ok()?;
        take(d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}

/// The stable launcher of an application kept in a version subfolder (`app-1.2.3`),
/// or Steam's, whose window belongs to a helper program.
pub fn stable_exe(exe: &str) -> String {
    if let Some(i) = exe.to_lowercase().find("\\bin\\cef\\").filter(|_| exe.to_lowercase().ends_with("\\steamwebhelper.exe")) {
        return format!("{}\\steam.exe", &exe[..i]);
    }
    let p = Path::new(exe);
    let stub = p.parent().filter(|d| d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("app-")))
        .and_then(Path::parent).zip(p.file_name()).map(|(d, f)| d.join(f));
    stub.filter(|s| s.exists()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| exe.into())
}

/// Target of a shortcut. Explorer's has no path, only an identifier.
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

/// What to keep in the dock for a shortcut or a program. Shortcuts are copied: removing the original must not break anything here.
pub fn pin_of(p: &Path) -> Option<Pin> {
    let is = |e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    if is("exe") { let exe = p.to_string_lossy().into_owned(); return Some(Pin { name: name_of(&exe), launch: exe.clone(), exe }) }
    if !is("lnk") { return None }
    let exe = link_target(p).ok()?;
    let to = shell::data_dir().ok()?.join("shortcuts");
    let _ = fs::create_dir_all(&to);
    let copy = kept_copy(p, &to).ok()?;
    let name = if exe.to_lowercase().ends_with("\\explorer.exe") { "Explorer".into() } else { p.file_stem()?.to_string_lossy().replace('\u{2024}', ".") };
    Some(Pin { name, launch: copy.to_string_lossy().into_owned(), exe })
}

/// A copy of this shortcut. Another one may have the same name: it stays, and this one takes a number.
fn kept_copy(from: &Path, dir: &Path) -> io::Result<PathBuf> {
    let (bytes, stem) = (fs::read(from)?, from.file_stem().unwrap_or_default().to_string_lossy());
    let mut n = 1;
    loop {
        let to = dir.join(if n == 1 { format!("{stem}.lnk") } else { format!("{stem} ({n}).lnk") });
        match fs::read(&to) {
            Ok(b) if b == bytes => return Ok(to),
            Err(e) if e.kind() == io::ErrorKind::NotFound => { fs::write(&to, &bytes)?; return Ok(to) }
            Ok(_) => n += 1,
            Err(e) => return Err(e),
        }
    }
}

/// The list of the taskbar: shell items, each after a zero and its length, up to 0xFF.
fn pinned_items(mut b: &[u8]) -> Vec<&[u8]> {
    let mut found = vec![];
    while let [0, a, b1, c, d, rest @ ..] = b {
        let n = u32::from_le_bytes([*a, *b1, *c, *d]) as usize;
        let Some(item) = rest.get(..n) else { break };
        // An item is a chain of parts, each starting with its size, and ends with a size of zero.
        let mut at = 0;
        while let Some(&[x, y]) = item.get(at..at + 2) {
            let size = u16::from_le_bytes([x, y]) as usize;
            if size == 0 { found.push(item); break }
            at += size.max(2);
        }
        b = &rest[n..];
    }
    found
}

/// A pinned item: a shortcut, or an application of the Store.
fn pin_of_item(item: &[u8]) -> Option<Pin> {
    let path = unsafe { take(SHCreateItemFromIDList::<IShellItem2>(item.as_ptr() as _).ok()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?)? };
    if !path.contains('!') || path.to_lowercase().ends_with(".lnk") { return pin_of(Path::new(&path)) }
    let exe = format!("shell:AppsFolder\\{}", path.rsplit('\\').next()?);
    Some(Pin { name: name_of(&exe), launch: exe.clone(), exe })
}

/// The applications pinned to the taskbar, in its order.
pub fn taskbar_pins() -> Vec<Pin> {
    com();
    let list = settings::read(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband", "Favorites", settings::BINARY).unwrap_or_default();
    let mut pins: Vec<Pin> = vec![];
    for p in pinned_items(&list).into_iter().filter_map(pin_of_item) { if !pins.iter().any(|q| q.exe.eq_ignore_ascii_case(&p.exe)) { pins.push(p) } }
    if !pins.is_empty() { return pins }
    // Without that list, its folder of shortcuts: same applications, no order.
    let Some(roaming) = std::env::var_os("APPDATA") else { return vec![] };
    let from = Path::new(&roaming).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut pins: Vec<Pin> = fs::read_dir(from).into_iter().flatten().flatten().filter_map(|f| pin_of(&f.path())).collect();
    pins.sort_by_key(|p| (p.name != "Explorer", p.name.to_lowercase()));
    pins
}

/// The pins of Windows in their order, then the ones only the dock has.
pub fn merged(windows: Vec<Pin>, mut mine: Vec<Pin>) -> Vec<Pin> {
    mine.retain(|p| !windows.iter().any(|w| same_app(&w.exe, &p.exe)));
    windows.into_iter().chain(mine).collect()
}

pub fn check_rules() {
    let draw = |s: &str| match s { "gone" => None, "page" => Some(vec![0]), _ => Some(vec![1]) };
    let page: &[u8] = &[0];
    assert_eq!(first_drawn(&["page", "a.exe"], Some(page), draw), Some(vec![1]), "a blank shortcut takes the icon of its program");
    assert_eq!(first_drawn(&["gone", "page"], Some(page), draw), None, "neither: the last good one");
    let (left, right) = ((0, 0, 1920, 1080), (1920, 0, 1920, 1080));
    assert!(covers_screen((0, 0, 3840, 1080), left) && covers_screen((0, 0, 3840, 1080), right), "one window over two screens");
    assert!(covers_screen((0, 0, 1920, 1080), left) && !covers_screen((0, 0, 1920, 1080), right), "one screen only");
    assert!(!covers_screen((0, 0, 1920, 1032), left), "room left for the dock");
    assert!(full_screen(false, WS_POPUP), "a game without a frame");
    assert!(full_screen(true, WS_POPUP), "a maximised browser gone full screen");
    assert!(!full_screen(true, WS_CAPTION | WS_THICKFRAME), "a maximised window");
    assert!(!full_screen(true, WS_THICKFRAME), "a maximised window that draws its own title bar");
    let r = |left, top, right, bottom| RECT { left, top, right, bottom };
    let (left, right) = (r(0, 0, 1920, 1000), r(1920, 0, 3200, 700));
    assert_eq!(moved(r(2185, 50, 2985, 650), right, left), r(265, 50, 1065, 650));
    assert_eq!(moved(r(1000, 300, 1900, 1000), left, right), r(2300, 0, 3200, 700));
    let list = [0, 6, 0, 0, 0, 4, 0, 7, 7, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0xFF];
    assert_eq!(pinned_items(&list), [&[4, 0, 7, 7, 0, 0][..], &[0, 0]]);
    assert!(pinned_items(&[0, 9, 0, 0, 0, 1]).is_empty()); // cut short
    assert!(pinned_items(&[0, 4, 0, 0, 0, 9, 0, 7, 7, 0xFF]).is_empty()); // a part larger than its item
    let pin = |exe: &str| Pin { name: exe.into(), launch: exe.into(), exe: exe.into() };
    assert_eq!(merged(vec![pin("b.exe"), pin("a.exe")], vec![pin("a.exe"), pin("c.exe")]), [pin("b.exe"), pin("a.exe"), pin("c.exe")]);
    // Word taken over from Windows does not chase Excel away, and does not collect its windows.
    let (word, excel) = (pin(r"C:\P\Office\WINWORD.EXE"), pin(r"C:\P\Office\EXCEL.EXE"));
    assert_eq!(merged(vec![word.clone()], vec![excel.clone()]), [word.clone(), excel.clone()]);
    assert_eq!((owner(&[&word, &excel], &excel.exe), owner(&[&word], &excel.exe)), (Some(1), None));
    for (from, to) in [("vivaldi_proxy", "vivaldi"), ("msedge_proxy", "msedge"), ("chrome_proxy", "brave"), ("private_browsing", "firefox")] {
        assert_eq!(owner(&[&pin(&format!(r"C:\P\x\{from}.exe"))], &format!(r"C:\P\x\{to}.exe")), Some(0), "{from}");
    }
    let (chrome, web) = (pin(r"C:\P\Chrome\chrome.exe"), pin(r"C:\P\Chrome\chrome_proxy.exe"));
    assert_eq!((owner(&[&web, &chrome], &chrome.exe), owner(&[&web], &chrome.exe), merged(vec![web.clone()], vec![chrome.clone()]).len()), (Some(1), Some(0), 2));
    // An application kept by its folder of the day is still the one of Windows.
    assert_eq!(merged(vec![pin(r"C:\U\a\Discord\Update.exe")], vec![pin(r"C:\U\a\Discord\app-1.0.9\Discord.exe")]).len(), 1);
}

/// Writes in a temporary folder, unlike the other checks.
pub fn check_copies() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("icynook-check-{}", std::process::id()));
    let (a, b, to) = (dir.join("a"), dir.join("b"), dir.join("to"));
    for d in [&a, &b, &to] { fs::create_dir_all(d)? }
    fs::write(a.join("Chrome.lnk"), b"work")?;
    fs::write(b.join("Chrome.lnk"), b"home")?;
    let (first, second, again) = (kept_copy(&a.join("Chrome.lnk"), &to)?, kept_copy(&b.join("Chrome.lnk"), &to)?, kept_copy(&a.join("Chrome.lnk"), &to)?);
    assert!(first != second && again == first && fs::read(&first)? == b"work");
    fs::remove_dir_all(dir)
}

pub fn launch(target: &str) -> Result<(), String> { run(target, windows::core::w!("open")) }

fn run(target: &str, verb: PCWSTR) -> Result<(), String> {
    com();
    let r = unsafe { ShellExecuteW(None, verb, &HSTRING::from(target), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err(format!("cannot open (code {})", r.0 as isize)) }
}

/// Opens a folder on the screen of the window `near`. File Explorer opens where it was last, whatever it is asked:
/// its new window is moved. `again`: one more window, even if one already shows this folder.
pub fn launch_folder(target: &str, near: isize, again: bool) -> Result<(), String> {
    let open = || windows().into_iter().filter(|w| w.exe.eq_ignore_ascii_case(crate::dock::EXPLORER)).map(|w| w.hwnd);
    let before: Vec<isize> = open().collect();
    run(target, if again { windows::core::w!("opennewwindow") } else { windows::core::w!("open") })?;
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(30));
        if let Some(h) = open().find(|h| !before.contains(h)) { bring_near(hwnd(h), hwnd(near)); break }
    }
    Ok(())
}

/// Moves a window to the screen of another one, at the same place on it.
fn bring_near(h: HWND, near: HWND) {
    unsafe {
        let (from, to) = (MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), MonitorFromWindow(near, MONITOR_DEFAULTTONEAREST));
        if from == to { return }
        let work = |m| { let mut i = MONITORINFO { cbSize: mem::size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(m, &mut i); i.rcWork };
        let mut p = WINDOWPLACEMENT { length: mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        if GetWindowPlacement(h, &mut p).is_err() { return }
        p.rcNormalPosition = moved(p.rcNormalPosition, work(from), work(to));
        let _ = SetWindowPlacement(h, &p);
    }
}

/// The same place on another screen, entirely inside it.
fn moved(r: RECT, from: RECT, to: RECT) -> RECT {
    let (w, h) = ((r.right - r.left).min(to.right - to.left), (r.bottom - r.top).min(to.bottom - to.top));
    let x = (to.left + r.left - from.left).clamp(to.left, to.right - w);
    let y = (to.top + r.top - from.top).clamp(to.top, to.bottom - h);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Where a folder really is: `shell:Downloads` becomes its path.
pub fn place_of(folder: &str) -> Option<String> { address(&item(folder).ok()?) }

fn address(i: &IShellItem2) -> Option<String> { unsafe { take(i.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?) } }

/// The folder each File Explorer window shows, in its front tab. May be slow: Explorer itself answers. Needs `com_apart`.
// ponytail: a folder open in a tab behind does not count, and opens again. Windows has no public way to choose a tab.
pub fn shown_folders() -> HashMap<isize, String> {
    let read = |all: &IShellWindows, n: i32| -> windows::core::Result<Option<(isize, String)>> {
        unsafe {
            let browser: IShellBrowser = all.Item(&VARIANT::from(n))?.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let tab = browser.GetWindow()?;
            let win = GetAncestor(tab, GA_ROOT);
            let front = FindWindowExW(Some(win), None, windows::core::w!("ShellTabWindowClass"), PCWSTR::null());
            if front.is_ok_and(|f| f != tab) { return Ok(None) }
            let list = browser.QueryActiveShellView()?.cast::<IFolderView>()?.GetFolder::<IPersistFolder2>()?.GetCurFolder()?;
            let shown = SHCreateItemFromIDList::<IShellItem2>(list).map(|i| address(&i));
            CoTaskMemFree(Some(list as _));
            Ok(shown?.map(|s| (win.0 as isize, s)))
        }
    };
    let Ok(all) = (unsafe { CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_ALL) }) else { return HashMap::new() };
    (0..unsafe { all.Count() }.unwrap_or(0)).filter_map(|n| read(&all, n).ok().flatten()).collect()
}

fn hwnd(h: isize) -> HWND { HWND(h as *mut c_void) }

/// Windows refuses the direct order for a window that runs as administrator, such as Task Manager,
/// but lets through the same request as from its own title bar.
fn arrange(h: HWND, how: SHOW_WINDOW_CMD, request: u32) {
    unsafe { if !ShowWindowAsync(h, how).as_bool() { let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(request as usize), LPARAM(0)); } }
}

pub fn focus(h: isize) {
    let h = hwnd(h);
    unsafe {
        if IsIconic(h).as_bool() { arrange(h, SW_RESTORE, SC_RESTORE); }
        let _ = SetForegroundWindow(h);
        let front = GetForegroundWindow();
        if front == h { return }
        // The click reached the page's process, not ours: Windows may refuse.
        // In that case, attach for a moment to the window that has the focus.
        let (me, other) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, None));
        if AttachThreadInput(me, other, true).as_bool() {
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, other, false);
        }
    }
}

pub fn minimize(h: isize) { arrange(hwnd(h), SW_MINIMIZE, SC_MINIMIZE) }

pub fn is_minimized(h: isize) -> bool { unsafe { IsIconic(hwnd(h)) }.as_bool() }

pub fn title(h: isize) -> String {
    let mut buf = [0u16; 256];
    unsafe { GetWindowTextW(hwnd(h), &mut buf) };
    text(&buf)
}

/// Above the other windows that stay on top, without taking the keyboard.
pub fn raise(h: isize) { let _ = unsafe { SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }; }

pub fn is_maximized(h: isize) -> bool { unsafe { IsZoomed(hwnd(h)) }.as_bool() }

pub fn toggle_maximize(h: isize) {
    let (how, request) = if is_maximized(h) { (SW_RESTORE, SC_RESTORE) } else { (SW_MAXIMIZE, SC_MAXIMIZE) };
    arrange(hwnd(h), how, request);
}

/// Like the window's cross: the application may still ask to save.
pub fn close(h: isize) { let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0)) }; }

pub const ICON: i32 = 128;

/// The icon of `target`, or of the program it starts. When Windows can give neither, the last one it gave.
/// An error when there never was one: the page shows a letter and asks again.
pub fn icon(target: &str, exe: &str) -> Result<Vec<u8>, String> {
    let blank = blank_page();
    let kept = shell::data_dir().ok().map(|d| d.join("icons"));
    let kept = kept.and_then(|d| fs::create_dir_all(&d).ok().map(|_| d.join(format!("{:016x}.rgba", hash(&(target, exe))))));
    let old = || kept.as_ref().and_then(|p| fs::read(p).ok()).filter(|b| b.len() == (ICON * ICON * 4) as usize);
    let sources = if target.eq_ignore_ascii_case(exe) { vec![target] } else { vec![target, exe] };
    match first_drawn(&sources, blank, |s| draw_icon(s).ok()) {
        Some(new) => {
            if let Some(p) = &kept { if old().as_ref() != Some(&new) { let _ = shell::write_atomic(p, &new); } }
            Ok(new)
        }
        None => old().ok_or_else(|| "no icon yet".into()),
    }
}

/// The first of these that Windows really draws: not an error, and not its blank page.
fn first_drawn(sources: &[&str], blank: Option<&[u8]>, draw: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    sources.iter().filter_map(|s| draw(s)).find(|i| blank != Some(i.as_slice()))
}

fn hash(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// The white page Windows answers with, without an error, when it cannot read an icon:
/// what it draws for a file of a type it does not know.
fn blank_page() -> Option<&'static [u8]> {
    static PAGE: OnceLock<Vec<u8>> = OnceLock::new();
    if PAGE.get().is_none() {
        let file = std::env::temp_dir().join("blank.icynook-blank");
        if fs::write(&file, []).is_ok() { if let Ok(i) = draw_icon(&file.to_string_lossy()) { let _ = PAGE.set(i); } }
    }
    PAGE.get().map(Vec::as_slice)
}

/// The icon as Windows draws it, in RGBA, `ICON` × `ICON`.
fn draw_icon(target: &str) -> windows::core::Result<Vec<u8>> {
    com();
    unsafe {
        let source = item(target)?.cast::<IShellItemImageFactory>()?;
        let get = || source.GetImage(SIZE { cx: ICON, cy: ICON }, SIIGBF_ICONONLY);
        // Windows sometimes answers "not ready yet" when both docks ask for the same icon.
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
            // Windows gives BGRA with colours already multiplied by the alpha.
            let un = |c: u8| (c as u32 * 255 / a).min(255) as u8;
            out[d..d + 4].copy_from_slice(&[un(raw[s + 2]), un(raw[s + 1]), un(raw[s]), a as u8]);
        } }
        Ok(out)
    }
}
