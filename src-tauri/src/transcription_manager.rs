use anyhow::Result;
use tokio::sync::Mutex;
// JoinHandle is used in the struct field
use std::sync::Arc;
use tracing::{error, info, warn};
use whisper_rs::WhisperContext;

use crate::models::{get_bundled_model_path, PyannoteModel};
use crate::stt::{self, process_audio_input, TranscriptionResult};
use crate::stt::{SileroVad, VadEngine};

pub struct TranscriptionManager {
    pub whisper_model_path: String,
    transcription_pipeline_handle: Mutex<Option<tokio::task::JoinHandle<()>>>,
    audio_sender: Mutex<Option<crossbeam::channel::Sender<Vec<f32>>>>,
    audio_receiver: Mutex<Option<crossbeam::channel::Receiver<Vec<f32>>>>,
    vad_engine: Arc<Mutex<Box<dyn VadEngine + Send>>>,
    on_transcription_result: Option<Arc<dyn Fn(Option<TranscriptionResult>) + Send + Sync>>,
    whisper_context: Arc<Mutex<Option<Arc<WhisperContext>>>>,
}

impl TranscriptionManager {
    pub fn new(whisper_model_path: String) -> Result<Self> {
        let vad_engine = Arc::new(Mutex::new(
            Box::new(SileroVad::new()?) as Box<dyn VadEngine + Send>
        ));

        Ok(Self {
            whisper_model_path,
            transcription_pipeline_handle: Mutex::new(None),
            audio_sender: Mutex::new(None),
            audio_receiver: Mutex::new(None),
            vad_engine,
            on_transcription_result: None,
            whisper_context: Arc::new(Mutex::new(None)),
        })
    }

    // separate function for async warm-up that can be used in parallel
    pub async fn warm_up_with_context(
        whisper_model_path: &str,
        whisper_context: Arc<Mutex<Option<Arc<WhisperContext>>>>,
    ) -> Result<()> {
        info!("Warming up TranscriptionManager - loading Whisper model...");

        let loaded_context = stt::load_whisper(whisper_model_path)
            .map_err(|e| anyhow::anyhow!("Failed to load whisper during warm_up: {}", e))?;

        *whisper_context.lock().await = Some(loaded_context);

        info!("Whisper model loaded and ready for transcription");
        Ok(())
    }

    pub fn set_callback(
        &mut self,
        callback: impl Fn(Option<TranscriptionResult>) + Send + Sync + 'static,
    ) {
        self.on_transcription_result = Some(Arc::new(callback));
    }

    pub fn get_whisper_context(&self) -> Arc<Mutex<Option<Arc<WhisperContext>>>> {
        self.whisper_context.clone()
    }

    pub async fn get_audio_sender(&self) -> Option<crossbeam::channel::Sender<Vec<f32>>> {
        self.audio_sender.lock().await.clone()
    }

    pub async fn set_audio_receiver(&self, receiver: crossbeam::channel::Receiver<Vec<f32>>) {
        *self.audio_receiver.lock().await = Some(receiver);
    }

    pub async fn start_transcription_pipeline(&mut self) -> Result<()> {
        // stop any existing pipeline
        self.stop_transcription_pipeline().await?;

        let (transcription_sender, transcription_receiver) =
            crossbeam::channel::bounded::<Option<TranscriptionResult>>(1000);

        let audio_receiver = self.audio_receiver.lock().await.take().unwrap();

        // use preloaded whisper context if available, otherwise load it
        let whisper_context = if let Some(context) = self.whisper_context.lock().await.clone() {
            info!("Using preloaded Whisper model");
            context
        } else {
            info!("Loading Whisper model (not preloaded)");
            stt::load_whisper(&self.whisper_model_path)
                .map_err(|e| anyhow::anyhow!("Failed to load whisper: {}", e))?
        };

        let vad_engine = self.vad_engine.clone();
        let segmentation_model_path = get_bundled_model_path(PyannoteModel::Segmentation).await?;
        let on_transcription_result = self.on_transcription_result.clone();

        // start audio processing pipeline
        let pipeline_handle = tokio::spawn(async move {
            info!("Transcription pipeline started");

            // audio processing task
            let audio_processing_handle = tokio::spawn(async move {
                let mut buffer: Vec<f32> = vec![];

                while let Ok(chunk) = audio_receiver.recv() {
                    buffer.extend_from_slice(&chunk);
                }

                info!("🎯 Pipeline received audio: {} samples", buffer.len());
                info!("Starting audio processing");

                if let Err(e) = process_audio_input(
                    buffer,
                    vad_engine.clone(),
                    &segmentation_model_path,
                    whisper_context.clone(),
                    &transcription_sender,
                )
                .await
                {
                    error!("❌ Error processing audio {:?}", e);
                }
            });

            // transcription result processing task
            let transcription_processing_handle = tokio::spawn(async move {
                while let Ok(transcription_result) = transcription_receiver.recv() {
                    // send transcription result via callback
                    if let Some(ref on_transcription_result) = on_transcription_result {
                        if let Some(transcription_result) = transcription_result {
                            info!(
                                "📝 Transcription result from '{}': '{}'",
                                transcription_result.device_name,
                                transcription_result.transcription
                            );

                            on_transcription_result(Some(transcription_result));
                        } else {
                            info!("📝 No transcription received");
                            on_transcription_result(None);
                        }
                    } else {
                        warn!("No transcription callback")
                    }
                }
            });

            // wait for either task to complete
            tokio::select! {
                _ = audio_processing_handle => {
                    info!("Audio processing task completed");
                }
                _ = transcription_processing_handle => {
                    info!("Transcription processing task completed");
                }
            }

            info!("Transcription pipeline stopped");
        });

        *self.transcription_pipeline_handle.lock().await = Some(pipeline_handle);
        info!("Transcription pipeline started successfully");
        Ok(())
    }

    pub async fn stop_transcription_pipeline(&self) -> Result<()> {
        if let Some(handle) = self.transcription_pipeline_handle.lock().await.take() {
            handle.abort();
            info!("Transcription pipeline stopped via stop_transcription_pipeline");
        }
        *self.audio_sender.lock().await = None;

        // drop the whisper context to free up memory
        *self.whisper_context.lock().await = None;

        Ok(())
    }
}

impl Drop for TranscriptionManager {
    fn drop(&mut self) {
        // abort any running transcription pipeline
        if let Ok(mut handle) = self.transcription_pipeline_handle.try_lock() {
            if let Some(task) = handle.take() {
                task.abort();
            }
        }

        info!("TranscriptionManager dropped and cleaned up");
    }
}
