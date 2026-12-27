//! Volume, network, notifications and music, for the icons of the top bar.
use serde::Serialize;
use windows::Win32::{
    Media::Audio::{eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    Networking::NetworkListManager::{INetworkListManager, NetworkListManager},
    System::Com::{CoCreateInstance, CLSCTX_ALL},
};

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// 0 to 100, or nothing without an audio output.
    volume: Option<u32>,
    muted: bool,
    internet: bool,
    /// Notifications waiting.
    notices: usize,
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
    let net = || -> windows::core::Result<bool> {
        unsafe { Ok(CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)?.IsConnectedToInternet()?.as_bool()) }
    }();
    Status { volume: sound.as_ref().ok().map(|s| s.0), muted: sound.is_ok_and(|s| s.1), internet: net.unwrap_or(false), notices: crate::notices::count(), music: crate::music::read() }
}
