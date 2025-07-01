use crate::audio::raw_audio::{AudioTimestamp, RawAudio};
use anyhow::{anyhow, Result};
use cpal::{
    traits::DeviceTrait, Device, InputCallbackInfo, SampleFormat, Stream, StreamConfig,
    StreamError, SupportedStreamConfig,
};
use tokio::sync::broadcast;

fn build_stream_for<T>(
    device: &Device,
    cfg: &StreamConfig,
    input_sample_rate: u32,
    channels: u16,
    tx: broadcast::Sender<RawAudio>,
    err_cb: impl FnMut(StreamError) + Send + 'static,
) -> Result<Stream>
where
    T: bytemuck::Pod + cpal::SizedSample,
{
    let device_name = device.name().unwrap_or("unknown".to_string()).to_string();
    let mut sample_position = 0u64;

    return Ok(device.build_input_stream(
        cfg,
        move |raw: &[T], info: &InputCallbackInfo| {
            let samples: &[f32] = bytemuck::cast_slice(raw);
            let frame_count = samples.len() / channels as usize;

            let _ = tx.send(RawAudio {
                data: samples.to_vec(),
                sample_rate: input_sample_rate,
                channels,
                device_name: device_name.clone(),
                timestamp: AudioTimestamp::from_cpal(&info.timestamp(), sample_position),
            });

            sample_position += frame_count as u64;
        },
        err_cb,
        None,
    )?);
}

pub fn build_input_stream(
    device: &Device,
    config: &SupportedStreamConfig,
    input_sample_rate: u32,
    channels: u16,
    raw_audio_tx: broadcast::Sender<RawAudio>,
    error_callback: impl FnMut(StreamError) + Send + 'static,
) -> Result<Stream> {
    let cfg = config.config();
    match config.sample_format() {
        SampleFormat::F32 => build_stream_for::<f32>(
            device,
            &cfg,
            input_sample_rate,
            channels,
            raw_audio_tx,
            error_callback,
        ),
        SampleFormat::I16 => build_stream_for::<i16>(
            device,
            &cfg,
            input_sample_rate,
            channels,
            raw_audio_tx,
            error_callback,
        ),
        SampleFormat::I32 => build_stream_for::<i32>(
            device,
            &cfg,
            input_sample_rate,
            channels,
            raw_audio_tx,
            error_callback,
        ),
        SampleFormat::I8 => build_stream_for::<i8>(
            device,
            &cfg,
            input_sample_rate,
            channels,
            raw_audio_tx,
            error_callback,
        ),
        fmt => Err(anyhow!("unsupported sample format: {:?}", fmt)),
    }
}
