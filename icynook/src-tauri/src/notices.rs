//! The Windows notifications, read with the user's permission. Nothing is kept nor sent.
use crate::{apps, dock::{Docks, Item}, weather};
use serde::Serialize;
use tauri::{AppHandle, Manager, WebviewWindow};
use windows::{
    core::Result,
    UI::Notifications::{KnownNotificationBindings, Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access}, NotificationKinds, UserNotification},
};

#[derive(Serialize)]
pub struct Notice { id: u32, key: String, app: String, title: String, text: String }

/// What the date panel shows. Without `allowed`, Windows keeps the notifications to itself.
#[derive(Serialize)]
pub struct Date { allowed: bool, notices: Vec<Notice>, weather: Option<weather::Now> }

fn listener() -> Result<Option<UserNotificationListener>> {
    let l = UserNotificationListener::Current()?;
    Ok((l.GetAccessStatus()? == Access::Allowed).then_some(l))
}

fn all(l: &UserNotificationListener) -> Result<Vec<UserNotification>> {
    Ok(l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().collect())
}

/// How many are waiting, for the dot of the bar. COM must be ready on this thread.
pub fn count() -> usize { listener().ok().flatten().and_then(|l| all(&l).ok()).map_or(0, |n| n.len()) }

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
    app.state::<Docks>().get().offer(win.label(), notices.iter().map(|n| Item::place(&n.key, n.app.clone(), "app")));
    Date { allowed: l.is_some(), notices, weather: weather::now() }
}

/// Clears one notification, or all of them.
#[tauri::command]
pub async fn clear_notices(id: Option<u32>) -> std::result::Result<(), String> {
    apps::com();
    let run = || -> Result<()> {
        let Some(l) = listener()? else { return Ok(()) };
        match id { Some(id) => l.RemoveNotification(id), None => l.ClearNotifications() }
    };
    run().map_err(|e| e.to_string())
}
