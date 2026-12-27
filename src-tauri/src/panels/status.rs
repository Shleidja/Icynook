//! Volume, network, notifications and music, for the icons of the top bar.
use serde::Serialize;
use windows::Win32::{
    Media::Audio::{eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    System::Com::{CoCreateInstance, CLSCTX_ALL},
};

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// 0 to 100, or nothing without an audio output.
    volume: Option<u32>,
    muted: bool,
    /// Nothing without a connection.
    net: Option<crate::panels::network::Link>,
    /// Notifications waiting.
    notices: usize,
    /// Badges of the Windows taskbar.
    #[serde(skip)]
    pub marks: Vec<crate::shell::taskbar::Mark>,
    pub music: Option<crate::panels::music::Track>,
}

/// What is worth reading: the rest costs time for nothing, on screen nowhere.
pub struct Needs { pub badges: bool, pub notices: bool, pub music: bool }

/// COM must be ready on this thread.
pub fn read(needs: Needs) -> Status {
    let sound = || -> windows::core::Result<(u32, bool)> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            Ok(((v.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, v.GetMute()?.as_bool()))
        }
    }();
    Status { volume: sound.as_ref().ok().map(|s| s.0), muted: sound.is_ok_and(|s| s.1), net: crate::panels::network::current(), notices: if needs.notices { crate::panels::notices::count() } else { 0 },
        marks: if needs.badges { crate::shell::taskbar::marks() } else { vec![] }, music: needs.music.then(crate::panels::music::read).flatten() }
}
