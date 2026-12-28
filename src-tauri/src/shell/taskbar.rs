//! What applications put on their button of the Windows taskbar. Discord marks unread messages there, not in a
//! notification. The hidden taskbar still says it to screen readers. Nothing is kept nor sent.
use crate::{apps, shell};
use windows::{
    core::{Result, BOOL},
    Win32::{
        Foundation::{HWND, LPARAM, TRUE},
        System::{Com::{CoCreateInstance, CLSCTX_INPROC_SERVER}, Variant::VARIANT},
        UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_HelpTextPropertyId, UIA_NamePropertyId},
        UI::WindowsAndMessaging::{EnumChildWindows, GetClassNameW},
    },
};

/// A button that shows something.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Mark {
    /// The identifier or the path of its application.
    id: String,
    /// The name of the application, as the button starts.
    name: String,
    /// The number it gives, 0 when it only says there is something.
    pub count: usize,
}

impl Mark {
    /// `help` is the text the application gave with its badge: "Unread messages", or "0 notifications" for none.
    pub fn new(id: &str, name: &str, help: &str) -> Option<Self> {
        let help = help.trim();
        let digits: String = help.chars().take_while(char::is_ascii_digit).collect();
        let count = digits.parse().ok();
        if help.is_empty() || count == Some(0) { return None }
        Some(Self { id: id.strip_prefix("Appid: ").unwrap_or(id).into(), name: name.split(" - ").next().unwrap_or_default().into(), count: count.unwrap_or(0) })
    }

    /// Is this the button of the application of this icon?
    pub fn of(&self, key: &str, name: &str) -> bool {
        let (id, key, name) = (self.id.to_lowercase(), key.to_lowercase(), name.to_lowercase());
        if key.strip_prefix("shell:appsfolder\\").unwrap_or(&key) == id || apps::same_app(&key, &id) { return true }
        // Installed by Squirrel, as Discord: "com.squirrel.Discord.Discord" ends with the name of the program.
        if id.strip_prefix("com.squirrel.").and_then(|s| s.rsplit('.').next()) == Some(name.as_str()) { return true }
        let shown = self.name.to_lowercase();
        !name.is_empty() && [String::new(), " épinglé".into(), " pinned".into()].iter().any(|end| shown == format!("{name}{end}"))
    }
}

/// The buttons of every screen that show something. One application may show it on one screen only.
/// COM must be ready on this thread.
pub fn marks() -> Vec<Mark> {
    let mut found = vec![];
    for bar in shell::taskbars() {
        for part in drawn(HWND(bar as _)) {
            if let Err(e) = read(part, &mut found) { eprintln!("taskbar: {e}") }
        }
    }
    found
}

/// Windows 11 draws its buttons in a window deep inside the taskbar: searched from the taskbar itself, none is found.
fn drawn(bar: HWND) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut class = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut class) } as usize;
        if String::from_utf16_lossy(&class[..n]) == "Windows.UI.Composition.DesktopWindowContentBridge" { unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) } }
        TRUE
    }
    let mut found: Vec<HWND> = vec![];
    let _ = unsafe { EnumChildWindows(Some(bar), Some(each), LPARAM(&mut found as *mut _ as isize)) };
    found
}

fn read(part: HWND, found: &mut Vec<Mark>) -> Result<()> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let is_button = ui.CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from("Taskbar.TaskListButtonAutomationPeer"))?;
        // Everything read in one call to Explorer.
        let cache = ui.CreateCacheRequest()?;
        for p in [UIA_AutomationIdPropertyId, UIA_NamePropertyId, UIA_HelpTextPropertyId] { cache.AddProperty(p)? }
        let buttons = ui.ElementFromHandle(part)?.FindAllBuildCache(TreeScope_Descendants, &is_button, &cache)?;
        for i in 0..buttons.Length()? {
            let b = buttons.GetElement(i)?;
            found.extend(Mark::new(&b.CachedAutomationId()?.to_string(), &b.CachedName()?.to_string(), &b.CachedHelpText()?.to_string()));
        }
    }
    Ok(())
}

pub fn check_rules() {
    let m = Mark::new("Appid: com.squirrel.Discord.Discord", "Discord épinglé", "Unread messages").unwrap();
    assert!(m.of(r"C:\U\a\AppData\Local\Discord\Update.exe", "Discord") && m.of(r"shell:AppsFolder\com.squirrel.Discord.Discord", "Other"));
    assert!(!m.of(r"C:\P\Spotify\Spotify.exe", "Spotify"));
    assert!(Mark::new("Appid: com.squirrel.Discord.Discord", "Discord - 1 running window", "0 notifications").is_none());
    assert!(Mark::new("Appid: a", "a", "").is_none());
    let m = Mark::new(r"Appid: C:\P\Chat\chat.exe", "Chat - 1 running window pinned", "3 new notifications").unwrap();
    assert!(m.count == 3 && m.of(r"c:\p\chat\chat.exe", "Something"));
    assert!(Mark::new("Appid: Valve.Steam.Client", "Steam épinglé", "News").unwrap().of(r"C:\P\Steam\steam.exe", "Steam"));
}
