use crate::{
    recording_manager::RecordingManger,
    transcription_manager::{TranscriptionCallback, TranscriptionManager},
};
use crossbeam::channel;
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;
use tracing::info;

#[derive(Debug, Clone)]
pub enum CoreState {
    Idle,
    Recording,
    Transcribing,
}

pub struct Core {
    pub state: CoreState,
    pub focused_app_pid: Option<i32>,

    pub recording_manager: RecordingManger,
    pub transcription_manager: TranscriptionManager,
    stop_token: Option<CancellationToken>,
    audio_receiver: Option<channel::Receiver<Vec<f32>>>,
    runtime: Runtime,
}

impl Core {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self {
            state: CoreState::Idle,
            focused_app_pid: None,
            recording_manager: RecordingManger::new(),
            transcription_manager: TranscriptionManager::new()?,
            stop_token: None,
            audio_receiver: None,
            runtime: Runtime::new().unwrap(),
        })
    }

    pub fn start_recording(&mut self) {
        info!("Core: start_recording called");
        let stop_token = CancellationToken::new();
        let (audio_sender, audio_receiver) = channel::unbounded();

        let set_receiver_future = self
            .transcription_manager
            .set_audio_receiver(audio_receiver.clone());
        self.runtime.block_on(set_receiver_future);

        // start warm-up in parallel - don't wait for it
        let whisper_context = self.transcription_manager.get_whisper_context();
        self.runtime.spawn(async move {
            if let Err(e) = TranscriptionManager::warm_up_with_context(whisper_context).await {
                info!("Failed to warm up transcription manager: {}", e);
            }
        });

        let future =
            self.recording_manager
                .start_audio_capture(None, stop_token.clone(), audio_sender);
        self.runtime.block_on(future).unwrap();

        self.stop_token = Some(stop_token);
        self.audio_receiver = Some(audio_receiver);
        self.state = CoreState::Recording;
    }

    pub fn stop_recording(&mut self) {
        info!("Core: stop_recording called");
        let future = self.recording_manager.stop_audio_capture();
        self.runtime.block_on(future).unwrap();
        self.stop_token = None;
        self.audio_receiver = None;
        self.state = CoreState::Idle;
    }

    pub fn start_transcribing(&mut self) {
        info!("Core: start_transcribing called");
        self.state = CoreState::Transcribing;

        let sender_future = self.transcription_manager.get_audio_sender();
        let _sender = self.runtime.block_on(sender_future);

        // start the transcription pipeline
        let future = self.transcription_manager.start_transcription_pipeline();
        if let Err(e) = self.runtime.block_on(future) {
            info!("Failed to start transcription pipeline: {}", e);
        }
    }

    pub fn set_transcription_callback(&mut self, callback: Arc<dyn TranscriptionCallback>) {
        self.transcription_manager.set_callback(callback);
    }
}
