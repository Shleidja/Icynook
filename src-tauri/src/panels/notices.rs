//! The Windows notifications, read with the user's permission. Nothing is kept nor sent.
use crate::{apps, dock::{Docks, Item}, panels::launcher::Entry, shell::tray, panels::weather};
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

/// How many are waiting, for the dot of the date. COM must be ready on this thread.
pub fn count() -> usize {
    listener().ok().flatten().and_then(|l| all(&l).ok()).map_or(0, |list| list.len())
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
