use anyhow::Result;
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;

use crate::audio::{
    capture_thread::spawn_continuous_audio_capture_thread,
    raw_audio::{AudioTimestamp, RawAudio},
};
use tracing::info;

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
        selected_input_device: String,
        stop_token: CancellationToken,
        audio_sender: crossbeam::channel::Sender<Vec<f32>>,
    ) -> Result<()> {
        *self.stop_token.lock().await = Some(stop_token.clone());
        *self.audio_sender.lock().await = Some(audio_sender.clone());

        // start microphone capture
        tokio::spawn(async move {
            info!(
                "Microphone audio capture task started for device: {}",
                selected_input_device
            );

            let (raw_audio_tx, mut raw_audio_rx) =
                broadcast::channel::<RawAudio>(RAW_AUDIO_BUFFER_SIZE);

            tokio::spawn(spawn_continuous_audio_capture_thread(
                selected_input_device.clone(),
                raw_audio_tx,
                stop_token.clone(),
            ));

            let _ = stop_token
                .run_until_cancelled(async {
                    loop {
                        match raw_audio_rx.recv().await {
                            Ok(packet) => {
                                audio_sender.send(packet.data.clone()).unwrap();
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
                selected_input_device
            );
        });

        Ok(())
    }
}
