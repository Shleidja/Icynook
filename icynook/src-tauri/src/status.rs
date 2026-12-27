//! Volume et réseau, pour les icônes de la barre du haut.
use serde::Serialize;
use windows::Win32::{
    Media::Audio::{eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator, MMDeviceEnumerator},
    Networking::NetworkListManager::{INetworkListManager, NetworkListManager},
    System::Com::{CoCreateInstance, CLSCTX_ALL},
};

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Status {
    /// De 0 à 100, ou rien sans sortie audio.
    volume: Option<u32>,
    muet: bool,
    internet: bool,
}

/// COM doit être prêt sur ce fil.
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
    Status { volume: sound.as_ref().ok().map(|s| s.0), muet: sound.is_ok_and(|s| s.1), internet: net.unwrap_or(false) }
}
