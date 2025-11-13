//! macOS ScreenCaptureKit-based system audio capture using cpal's ScreenCaptureKit host.
//! Mirrors `screenpipe` approach when compiled with feature `sc_kit_cpal`.
//! Fallback stubs return errors when the feature is not enabled.

#[cfg(target_os = "macos")]
use anyhow::{anyhow, Result};

// Implementation using cpal's ScreenCaptureKit host, enabled via feature flag
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
use tokio::sync::broadcast;
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
use tokio_util::sync::CancellationToken;
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
use tracing::{error, info, warn};
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
use crate::audio::{raw_audio::RawAudio, stream};

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
fn choose_best_supported_input_config(device: &cpal::Device) -> Result<cpal::SupportedStreamConfig> {
    let configs = device.supported_input_configs()?;
    let best = configs
        .max_by(|a, b| a
            .max_sample_rate()
            .0
            .cmp(&b.max_sample_rate().0)
            .then(a.channels().cmp(&b.channels()))
        )
        .ok_or_else(|| anyhow!("no supported input configs"))?;
    Ok(best.with_sample_rate(best.max_sample_rate()))
}

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
async fn get_screen_capture_host_with_retry(max_retries: usize) -> Result<cpal::Host> {
    let mut retries = 0usize;
    let mut delay_ms = 10u64;
    loop {
        match cpal::host_from_id(cpal::HostId::ScreenCaptureKit) {
            Ok(host) => return Ok(host),
            Err(e) => {
                if retries >= max_retries {
                    return Err(anyhow!("failed to get ScreenCaptureKit host after retries: {}", e));
                }
                let sleep = std::time::Duration::from_millis(delay_ms);
                warn!(
                    "ScreenCaptureKit host unavailable, retrying in {}ms: {}",
                    delay_ms,
                    e
                );
                tokio::time::sleep(sleep).await;
                retries += 1;
                delay_ms = std::cmp::min(delay_ms * 2, 1000);
            }
        }
    }
}

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
pub async fn list_system_audio_devices() -> Result<Vec<String>> {
    let host = get_screen_capture_host_with_retry(3).await?;
    let mut names = Vec::new();
    for device in host.input_devices()? {
        if let Ok(name) = device.name() {
            names.push(name);
        }
    }
    Ok(names)
}

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
pub async fn spawn_system_audio_capture_thread(
    selected_output_device: String,
    raw_audio_tx: broadcast::Sender<RawAudio>,
    stop_token: CancellationToken,
) -> Result<()> {
    let host = get_screen_capture_host_with_retry(3).await?;

    let device = host
        .input_devices()
        .map_err(|e| anyhow!("failed to get SC input devices: {}", e))?
        .into_iter()
        .find(|d| d.name().map(|n| n == selected_output_device).unwrap_or(false))
        .ok_or_else(|| anyhow!("No ScreenCaptureKit device: {}", selected_output_device))?;

    let config = choose_best_supported_input_config(&device)?;
    let input_sample_rate = config.sample_rate().0;
    let channels = config.channels();
    let device_name = device.name().unwrap_or_else(|_| "Unknown SC Device".to_string());

    let stop_token_clone = stop_token.clone();

    tokio::task::spawn_blocking(move || {
        info!("(System Audio) building SC input stream for device: {}", device_name);

        let err_fn = |err| error!("(System Audio) cpal stream error: {}", err);

        let stream = match stream::build_input_stream(
            &device,
            &config,
            input_sample_rate,
            channels,
            raw_audio_tx,
            err_fn,
        ) {
            Ok(s) => s,
            Err(e) => {
                error!("(System Audio) Failed to build SC input stream: {}", e);
                return;
            }
        };

        info!("(System Audio) starting SC stream.play()");
        if let Err(e) = stream.play() {
            error!("(System Audio) Failed to play SC stream: {}", e);
            return;
        }

        info!("(System Audio) running; waiting for stop signal");
        while !stop_token_clone.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        info!("(System Audio) stop requested; pausing stream");
        if let Err(e) = stream.pause() {
            error!("(System Audio) Failed to pause SC stream: {}", e);
        }
        drop(stream);
        info!("(System Audio) SC stream dropped");
    });

    Ok(())
}

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
pub struct ScreenAudioCapturer {
    device_name: String,
    stop_token: CancellationToken,
}

#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
impl ScreenAudioCapturer {
    pub fn new(device_name: String) -> Self {
        Self {
            device_name,
            stop_token: CancellationToken::new(),
        }
    }

    pub fn stop_token(&self) -> CancellationToken { self.stop_token.clone() }

    pub async fn start(&self, tx: broadcast::Sender<RawAudio>) -> Result<()> {
        spawn_system_audio_capture_thread(self.device_name.clone(), tx, self.stop_token.clone()).await
    }

    pub async fn stop(&self) -> Result<()> {
        self.stop_token.cancel();
        Ok(())
    }
}

#[cfg(test)]
#[cfg(all(target_os = "macos", feature = "sc_kit_cpal"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn list_devices_does_not_panic() {
        let _ = list_system_audio_devices().await; // permissive in CI
    }
}

// Fallback stubs when feature is disabled
#[cfg(all(target_os = "macos", not(feature = "sc_kit_cpal")))]
pub async fn list_system_audio_devices() -> Result<Vec<String>> {
    Err(anyhow!("ScreenCaptureKit cpal host not enabled (feature sc_kit_cpal)"))
}

#[cfg(all(target_os = "macos", not(feature = "sc_kit_cpal")))]
pub async fn spawn_system_audio_capture_thread(
    _selected_output_device: String,
    _raw_audio_tx: tokio::sync::broadcast::Sender<crate::audio::raw_audio::RawAudio>,
    _stop_token: tokio_util::sync::CancellationToken,
) -> Result<()> {
    Err(anyhow!("ScreenCaptureKit cpal host not enabled (feature sc_kit_cpal)"))
}

#[cfg(all(target_os = "macos", not(feature = "sc_kit_cpal")))]
pub struct ScreenAudioCapturer;

#[cfg(all(target_os = "macos", not(feature = "sc_kit_cpal")))]
impl ScreenAudioCapturer {
    pub fn new(_device_name: String) -> Self { Self }
    pub async fn start(&self, _tx: tokio::sync::broadcast::Sender<crate::audio::raw_audio::RawAudio>) -> Result<()> { 
        Err(anyhow!("ScreenCaptureKit cpal host not enabled (feature sc_kit_cpal)"))
    }
    pub async fn stop(&self) -> Result<()> { Ok(()) }
}

#[cfg(target_os = "macos")]
pub fn check_screen_recording_permission() -> Result<bool> {
    // Try to get the ScreenCaptureKit host to check if we have permission
    match cpal::host_from_id(cpal::HostId::ScreenCaptureKit) {
        Ok(_) => Ok(true),
        Err(_) => Ok(false),
    }
}
