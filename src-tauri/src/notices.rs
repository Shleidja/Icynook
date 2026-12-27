//! The Windows notifications, read with the user's permission. Nothing is kept nor sent.
use crate::{apps, dock::{Docks, Item}, launcher::Entry, tray, weather};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::{
    core::Result,
    UI::Notifications::{KnownNotificationBindings, Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access}, NotificationKinds, UserNotification},
};

#[derive(Serialize)]
pub struct Notice { id: u32, key: String, app: String, title: String, text: String }

/// What the date panel shows, applications with a notification icon first. Without `allowed`, Windows keeps the notifications to itself.
#[derive(Serialize)]
pub struct Date { tray: Vec<Entry>, allowed: bool, notices: Vec<Notice>, weather: Option<weather::Now> }

fn listener() -> Result<Option<UserNotificationListener>> {
    let l = UserNotificationListener::Current()?;
    Ok((l.GetAccessStatus()? == Access::Allowed).then_some(l))
}

fn all(l: &UserNotificationListener) -> Result<Vec<UserNotification>> {
    Ok(l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().collect())
}

/// A notification still in Windows: enough to put a dot on the icon of its application.
#[derive(Clone, Default, PartialEq)]
pub struct Waiting { pub id: u32, pub key: String, pub name: String }

/// Those waiting, for the dots of the bar and the dock. COM must be ready on this thread.
pub fn waiting() -> Vec<Waiting> {
    let list = listener().ok().flatten().and_then(|l| all(&l).ok()).unwrap_or_default();
    list.iter().map(|n| {
        let from = n.AppInfo().ok();
        let key = from.as_ref().and_then(|a| a.AppUserModelId().ok()).map(|id| format!("shell:AppsFolder\\{id}")).unwrap_or_default();
        let name = from.and_then(|a| a.DisplayInfo().ok()?.DisplayName().ok()).map(|n| n.to_string()).unwrap_or_default();
        Waiting { id: n.Id().unwrap_or_default(), key, name }
    }).collect()
}

/// Is this notification from the application of this icon? Store applications share their identifier with it;
/// the others, such as Discord, only their name.
pub fn from_app(n: &Waiting, key: &str, name: &str) -> bool {
    n.key.eq_ignore_ascii_case(key) || !n.name.is_empty() && n.name.eq_ignore_ascii_case(name)
}

pub fn check_rules() {
    let n = Waiting { id: 1, key: r"shell:AppsFolder\com.squirrel.Discord.Discord".into(), name: "Discord".into() };
    assert!(from_app(&n, r"C:\U\a\Discord\Update.exe", "discord"));
    assert!(from_app(&n, r"shell:appsfolder\com.squirrel.discord.discord", "Other"));
    assert!(!from_app(&n, r"C:\P\mail.exe", "Mail"));
    assert!(!from_app(&Waiting::default(), r"C:\P\a.exe", ""));
}

fn read(n: &UserNotification) -> Result<Notice> {
    let from = n.AppInfo()?;
    let mut lines = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string());
    Ok(Notice {
        id: n.Id()?, key: format!("shell:AppsFolder\\{}", from.AppUserModelId()?), app: from.DisplayInfo()?.DisplayName()?.to_string(),
        title: lines.next().unwrap_or_default(), text: lines.collect::<Vec<_>>().join(" ").chars().take(300).collect(),
    })
}

/// Most recent first. The page may then open the applications they come from.
#[tauri::command]
pub async fn date(app: AppHandle, win: WebviewWindow) -> Date {
    apps::com();
    let l = listener().ok().flatten();
    if l.is_none() {
        // Windows only lets the main thread ask, and only answers once.
        let _ = app.run_on_main_thread(|| { let _ = UserNotificationListener::Current().and_then(|l| l.RequestAccessAsync()); });
    }
    let mut notices: Vec<Notice> = l.as_ref().and_then(|l| all(l).ok()).unwrap_or_default().iter().filter_map(|n| read(n).ok()).collect();
    notices.sort_by_key(|n| std::cmp::Reverse(n.id));
    notices.truncate(30);
    let (mut running, open) = (apps::tray(), apps::windows());
    // With a window and no icon, it is not in the background: the dock has it.
    running.retain(|k| tray::known(k) || !open.iter().any(|w| apps::stable_exe(&w.exe).eq_ignore_ascii_case(k)));
    let docks = app.state::<Docks>();
    let mut s = docks.get();
    let mut tray: Vec<Entry> = running.into_iter().map(|k| { let name = s.names.entry(k.clone()).or_insert_with(|| apps::name_of(&k)).clone(); Entry::new(k, name) }).collect();
    tray.sort_by_key(|e| e.name.to_lowercase());
    s.offer(win.label(), tray.iter().map(|e| (&e.key, &e.name)).chain(notices.iter().map(|n| (&n.key, &n.app))).map(|(k, n)| Item::place(k, n.clone(), "app")));
    Date { tray, allowed: l.is_some(), notices, weather: weather::now() }
}

/// Clears one notification, or all of them.
#[tauri::command]
pub async fn clear_notices(id: Option<u32>) -> std::result::Result<(), String> {
    apps::com();
    let run = || -> Result<()> {
        let Some(l) = listener()? else { return Ok(()) };
        // One by one: Windows refuses to clear everything at once for an application installed this way.
        for id in match id { Some(id) => vec![id], None => all(&l)?.iter().filter_map(|n| n.Id().ok()).collect() } { l.RemoveNotification(id)? }
        Ok(())
    };
    run().map_err(|e| e.to_string())
}
