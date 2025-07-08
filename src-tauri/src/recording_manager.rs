use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait};
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;

use crate::audio::{capture_thread::spawn_continuous_audio_capture_thread, raw_audio::RawAudio};
use crate::stt::TARGET_SAMPLE_RATE;
use crate::utils::audio::{audio_to_mono, normalize_v2, resample};
use tracing::{error, info};

pub struct RecordingManger {
    stop_token: Mutex<Option<CancellationToken>>,
    audio_sender: Mutex<Option<crossbeam::channel::Sender<Vec<f32>>>>,
}

const RAW_AUDIO_BUFFER_SIZE: usize = 1024;

impl RecordingManger {
    pub fn new() -> Self {
        Self {
            stop_token: Mutex::new(None),
            audio_sender: Mutex::new(None),
        }
    }

    pub async fn start_audio_capture(
        &self,
        selected_input_device: Option<String>,
        stop_token: CancellationToken,
        audio_sender: crossbeam::channel::Sender<Vec<f32>>,
    ) -> Result<()> {
        *self.stop_token.lock().await = Some(stop_token.clone());
        *self.audio_sender.lock().await = Some(audio_sender.clone());

        let default_device = cpal::default_host()
            .default_input_device()
            .map(|d| d.name().unwrap_or("Unknown Device".to_string()));

        let device = selected_input_device.or(default_device).unwrap();

        // start microphone capture
        tokio::spawn(async move {
            info!(
                "Microphone audio capture task started for device: {}",
                device
            );

            let (raw_audio_tx, mut raw_audio_rx) =
                broadcast::channel::<RawAudio>(RAW_AUDIO_BUFFER_SIZE);

            tokio::spawn(spawn_continuous_audio_capture_thread(
                device.clone(),
                raw_audio_tx,
                stop_token.clone(),
            ));

            let _ = stop_token
                .run_until_cancelled(async {
                    loop {
                        match raw_audio_rx.recv().await {
                            Ok(packet) => {
                                let mono = audio_to_mono(&packet.data, packet.channels);

                                let resampled_packet =
                                    match resample(&mono, packet.sample_rate, TARGET_SAMPLE_RATE) {
                                        Ok(resampled) => resampled,
                                        Err(e) => {
                                            error!("(Audio Thread) Error resampling audio: {}", e);
                                            return;
                                        }
                                    };

                                let normalized_packet = normalize_v2(&resampled_packet);

                                if let Err(e) = audio_sender.send(normalized_packet) {
                                    error!("(Audio Thread) Error sending audio: {}", e);
                                    break;
                                }
                            }
                            Err(broadcast::error::RecvError::Lagged(num_skipped)) => {
                                eprintln!("(Mic Audio) Audio data channel lagged, skipped {} messages.", num_skipped);
                            }
                            Err(broadcast::error::RecvError::Closed) => {
                                eprintln!("(Mic Audio) Audio source channel closed. Stopping capture loop.");
                                break;
                            }
                        }
                    }
                })
                .await;

            info!("(Mic Audio) Capture loop stopped.");
            info!(
                "Microphone audio capture task finished for device: {}",
                device
            );
        });

        Ok(())
    }

    pub async fn stop_audio_capture(&self) -> Result<()> {
        if let Some(token) = self.stop_token.lock().await.take() {
            token.cancel();
            info!("Audio capture stop signal sent.");
        }
        *self.audio_sender.lock().await = None;
        Ok(())
    }
}
