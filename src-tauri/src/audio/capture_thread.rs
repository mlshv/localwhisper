use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::thread;
use tokio::sync::broadcast;
use tracing::{error, info};

use crate::audio::{raw_audio::RawAudio, stream};

pub async fn spawn_continuous_audio_capture_thread(
    selected_input_device: String,
    raw_audio_tx: broadcast::Sender<RawAudio>,
    stop_token: tokio_util::sync::CancellationToken,
) -> Result<(), anyhow::Error> {
    let host = cpal::default_host();
    let device = host
        .input_devices()
        .map_err(|e| anyhow::anyhow!("Failed to get input devices: {:?}", e))?
        .into_iter()
        .find(|d| d.name().unwrap_or("Unknown Device".to_string()) == selected_input_device)
        .ok_or_else(|| anyhow::anyhow!("No input device"))?;

    let config = device.default_input_config()?;
    let input_sample_rate = config.sample_rate().0;
    let input_channels = config.channels();
    let device_name = device
        .name()
        .unwrap_or_else(|_| "Unknown Device".to_string());

    let stop_token_clone = stop_token.clone();

    tokio::task::spawn_blocking(move || {
        info!(
            "(Audio Thread) [{:?}] Started for device: {}",
            thread::current().id(),
            device_name
        );

        let err_fn_thread = |err| eprintln!("(Audio Thread) Error on cpal stream: {}", err);

        info!("(Audio Thread) Building input stream");
        let stream = match stream::build_input_stream(
            &device,
            &config,
            input_sample_rate,
            input_channels,
            raw_audio_tx,
            err_fn_thread,
        ) {
            Ok(s) => s,
            Err(e) => {
                error!("(Audio Thread) Failed to build input stream: {}", e);
                return;
            }
        };

        info!("(Audio Thread) Calling stream.play()");
        if let Err(e) = stream.play() {
            error!("(Audio Thread) Failed to play stream: {}", e);
            return;
        }

        info!("(Audio Thread) Recording started, waiting for stop signal...");

        // Keep the stream alive by polling the cancellation token
        while !stop_token_clone.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }

        info!("(Audio Thread) Stopping stream...");
        if let Err(e) = stream.pause() {
            error!("(Audio Thread) Failed to pause stream: {}", e);
        }
        info!("(Audio Thread) Dropping stream");
        drop(stream);
    })
    .await
    .map_err(|e| anyhow::anyhow!("Audio thread panicked: {:?}", e))?;

    info!("(Audio Thread) Stop signal received, ending recording.");

    Ok(())
}
