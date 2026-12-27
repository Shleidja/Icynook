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
    net: Option<crate::network::Link>,
    /// Notifications waiting.
    notices: usize,
    #[serde(skip)]
    pub waiting: Vec<crate::notices::Waiting>,
    /// Badges of the Windows taskbar.
    #[serde(skip)]
    pub marks: Vec<crate::taskbar::Mark>,
    pub music: Option<crate::music::Track>,
}

/// COM must be ready on this thread.
pub fn read() -> Status {
    let sound = || -> windows::core::Result<(u32, bool)> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            Ok(((v.GetMasterVolumeLevelScalar()? * 100.0).round() as u32, v.GetMute()?.as_bool()))
        }
    }();
    let waiting = crate::notices::waiting();
    Status { volume: sound.as_ref().ok().map(|s| s.0), muted: sound.is_ok_and(|s| s.1), net: crate::network::current(), notices: waiting.len(), waiting, marks: crate::taskbar::marks(), music: crate::music::read() }
}
