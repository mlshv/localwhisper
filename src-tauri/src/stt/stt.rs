use anyhow::Result;
use std::{path::PathBuf, sync::Arc};
use tracing::{error, info};
use vad_rs::VadStatus;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::{
    stt::TranscriptionResult,
    utils::audio::{average_noise_spectrum, spectral_subtraction},
};

use super::{
    segment::{get_segments, SpeechSegment},
    vad::VadEngine,
};
use tokio::sync::Mutex;

// openai whisper requires 16kHz
pub const TARGET_SAMPLE_RATE: u32 = 16000;

pub async fn prepare_segments(
    audio_data: &[f32],
    vad_engine: Arc<Mutex<Box<dyn VadEngine + Send>>>,
    segmentation_model_path: &PathBuf,
) -> Result<(tokio::sync::mpsc::Receiver<SpeechSegment>, bool)> {
    let frame_size = 1600;
    let vad_engine = vad_engine.clone();

    let mut noise = 0.;
    let mut audio_frames = Vec::new();
    let mut total_chunks = 0;
    let mut speech_chunks = 0;

    for chunk in audio_data.chunks(frame_size) {
        total_chunks += 1;

        let mut new_chunk = chunk.to_vec();
        let status = vad_engine.lock().await.audio_type(chunk);
        match status {
            Ok(VadStatus::Speech) => {
                if let Ok(processed_audio) = spectral_subtraction(chunk, noise) {
                    new_chunk = processed_audio;
                    speech_chunks += 1;
                }
            }
            Ok(VadStatus::Unknown) => {
                noise = average_noise_spectrum(chunk);
            }
            _ => {}
        }
        audio_frames.extend(new_chunk);
    }

    let speech_ratio = speech_chunks as f32 / total_chunks as f32;
    let min_speech_ratio = vad_engine.lock().await.get_min_speech_ratio();

    info!(
        "speech ratio: {}, min_speech_ratio: {}, audio_chunks: {}, speech_chunks: {}",
        speech_ratio, min_speech_ratio, total_chunks, speech_chunks
    );

    let threshold_met = speech_ratio > min_speech_ratio;

    let (tx, rx) = tokio::sync::mpsc::channel(100);
    if !audio_frames.is_empty() && threshold_met {
        let segments = get_segments(&audio_data, 16000, segmentation_model_path)?;

        for segment in segments {
            match segment {
                Ok(segment) => {
                    if let Err(e) = tx.send(segment).await {
                        error!("failed to send segment: {:?}", e);
                        break;
                    }
                }
                Err(e) => {
                    error!("failed to get segment: {:?}", e);
                    return Err(e);
                }
            }
        }
    }

    Ok((rx, threshold_met))
}

pub fn process_with_whisper(
    audio: Vec<f32>,
    whisper_context: Arc<WhisperContext>,
) -> anyhow::Result<String, anyhow::Error> {
    if audio.is_empty() {
        return Err(anyhow::anyhow!("Cannot process empty audio."));
    }
    let mut state = whisper_context
        .create_state()
        .map_err(|e| anyhow::anyhow!("failed to create state: {:?}", e))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });

    // explicit language settings speeds up realtime transcription
    params.set_language(Some("ru"));

    // we also explicitly disable anything that prints to stdout
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);

    state
        .full(params, &audio[..])
        .map_err(|e| anyhow::anyhow!("failed to run model: {:?}", e))?;

    let num_segments = state
        .full_n_segments()
        .map_err(|e| anyhow::anyhow!("failed to get number of segments: {:?}", e))?;

    let mut transcript = String::new();

    for i in 0..num_segments {
        // Get the transcribed text and timestamps for the current segment.
        let segment = state
            .full_get_segment_text(i)
            .map_err(|e| anyhow::anyhow!("failed to get segment text: {:?}", e))?;

        transcript.push_str(&segment);
    }

    Ok(transcript.trim().to_string())
}

pub fn load_whisper() -> Result<Arc<WhisperContext>, anyhow::Error> {
    // TODO: download model instead of using local hard-coded path
    // example: https://github.com/mediar-ai/screenpipe/blob/8e84fd51fed3183b90ad1d0cdfd6fe89c6b41816/screenpipe-audio/src/transcription/whisper/model.rs#L8
    let model_path =
        "/Users/m/code/lfg/huddlenote/.ai/context/whisper.cpp/models/ggml-large-v3-turbo.bin";
    println!("Loading whisper model from {}...", model_path);

    let ctx = Arc::new(
        WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
            .map_err(|e| anyhow::anyhow!("Failed to load model: {:?}", e))?,
    );

    println!("Whisper model loaded successfully.");
    Ok(ctx)
}

pub async fn process_audio_input(
    audio: Vec<f32>,
    vad_engine: Arc<Mutex<Box<dyn VadEngine + Send>>>,
    segmentation_model_path: &PathBuf,
    whisper_context: Arc<WhisperContext>,
    output_sender: &crossbeam::channel::Sender<Option<TranscriptionResult>>,
) -> anyhow::Result<(), anyhow::Error> {
    let (mut segments, speech_ratio_ok) =
        prepare_segments(&audio, vad_engine, &segmentation_model_path).await?;

    if !speech_ratio_ok {
        info!("Sending None as process_audio_input output");
        let _ = output_sender.send(None);

        // // for debug:
        // debug!("Sending mock transcription result");
        // let _ = output_sender.send(Some(TranscriptionResult {
        //     transcription: "There is no cake, the cake is a lie".to_string(),
        //     device_name: "input".to_string(),
        // }));

        return Ok(());
    }

    while let Some(segment) = segments.recv().await {
        let result = process_with_whisper(segment.samples, whisper_context.clone());

        if let Ok(result) = result {
            if !result.trim().is_empty() {
                let transcription_result = TranscriptionResult {
                    transcription: result,
                    device_name: "input".to_string(),
                };

                if output_sender.send(Some(transcription_result)).is_err() {
                    error!("Error sending transcription result to output sender");
                    break;
                }
            }
        }
    }

    Ok(())
}
