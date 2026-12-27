//! What is playing, from the media controls of Windows. Spotify gives everything, browsers less.
use crate::apps;
use serde::Serialize;
use std::sync::OnceLock;
use tauri::ipc::Response;
use windows::{
    core::Result,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Playback,
    },
    Storage::Streams::DataReader,
};

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Track { pub title: String, pub artist: String, pub playing: bool }

/// In seconds. `duration` is 0 when the player does not say.
#[derive(Serialize)]
pub struct Details { #[serde(flatten)] track: Track, position: f64, duration: f64, can_seek: bool, can_previous: bool, can_next: bool }

fn playing(s: &Session) -> bool { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|p| p == Playback::Playing) }

/// What plays first, then Spotify, then what Windows considers current.
fn session() -> Result<Option<Session>> {
    // Asked once: the manager follows the players by itself.
    static ALL: OnceLock<Manager> = OnceLock::new();
    let all = match ALL.get() { Some(all) => all, None => { let new = Manager::RequestAsync()?.join()?; ALL.get_or_init(|| new) } };
    let current = all.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).unwrap_or_default();
    Ok(all.GetSessions()?.into_iter().max_by_key(|s| {
        let id = s.SourceAppUserModelId().unwrap_or_default();
        (playing(s), id.to_string().to_lowercase().contains("spotify"), id == current)
    }))
}

fn track(s: &Session) -> Result<Track> {
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Track { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), playing: playing(s) })
}

/// COM must be ready on this thread.
pub fn read() -> Option<Track> { session().ok()?.and_then(|s| track(&s).ok()).filter(|t| !t.title.is_empty()) }

/// Ticks of 100 ns since 1601, like the dates of the player.
fn now() -> i64 {
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    (unix.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

fn details(s: &Session) -> Result<Details> {
    let (track, line, can) = (track(s)?, s.GetTimelineProperties()?, s.GetPlaybackInfo()?.Controls()?);
    let secs = |t: windows::Foundation::TimeSpan| t.Duration as f64 / 1e7;
    let duration = (secs(line.EndTime()?) - secs(line.StartTime()?)).max(0.0);
    // Players only write their position down now and then: add the time since.
    let since = if track.playing { (now() - line.LastUpdatedTime()?.UniversalTime).max(0) as f64 / 1e7 } else { 0.0 };
    Ok(Details {
        position: (secs(line.Position()?) + since).min(duration), duration, track,
        can_seek: can.IsPlaybackPositionEnabled()?, can_previous: can.IsPreviousEnabled()?, can_next: can.IsNextEnabled()?,
    })
}

#[tauri::command]
pub async fn music() -> std::result::Result<Option<Details>, String> {
    apps::com();
    session().and_then(|s| s.map(|s| details(&s)).transpose()).map_err(|e| e.to_string())
}

/// The cover, as the player gives it. Empty without one.
#[tauri::command]
pub async fn cover() -> Response {
    apps::com();
    let read = || -> Result<Vec<u8>> {
        let Some(s) = session()? else { return Ok(vec![]) };
        let stream = s.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
        let size = (stream.Size()? as u32).min(8_000_000);
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0; reader.UnconsumedBufferLength()? as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    Response::new(read().unwrap_or_default())
}

#[tauri::command]
pub async fn music_action(action: String, position: Option<f64>) -> std::result::Result<(), String> {
    apps::com();
    let run = || -> Result<()> {
        let Some(s) = session()? else { return Ok(()) };
        match action.as_str() {
            "toggle" => s.TryTogglePlayPauseAsync()?.join()?,
            "next" => s.TrySkipNextAsync()?.join()?,
            "previous" => s.TrySkipPreviousAsync()?.join()?,
            "seek" => s.TryChangePlaybackPositionAsync((position.unwrap_or(0.0).max(0.0) * 1e7) as i64)?.join()?,
            _ => false,
        };
        Ok(())
    };
    run().map_err(|e| e.to_string())
}
