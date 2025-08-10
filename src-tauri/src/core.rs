use std::sync::Arc;

use crate::{
    recording_manager::RecordingManger, stt::TranscriptionResult,
    transcription_manager::TranscriptionManager,
};
use crossbeam::channel;
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;
use tracing::info;
use ts_rs::TS;

#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize, TS)]
pub enum CoreState {
    #[default]
    Idle,
    Recording,
    Transcribing,
}

pub struct Core {
    pub state: CoreState,
    pub callback: Option<Arc<dyn CoreCallback>>,

    pub recording_manager: RecordingManger,
    pub transcription_manager: TranscriptionManager,

    stop_token: Option<CancellationToken>,
    audio_receiver: Option<channel::Receiver<Vec<f32>>>,
    runtime: Runtime,
}

impl Core {
    pub fn new(whisper_model_path: String) -> anyhow::Result<Self> {
        let transcription_manager = TranscriptionManager::new(whisper_model_path)?;

        Ok(Self {
            state: CoreState::Idle,
            callback: None,
            recording_manager: RecordingManger::new(),
            transcription_manager,
            stop_token: None,
            audio_receiver: None,
            runtime: Runtime::new().unwrap(),
        })
    }

    pub fn set_state(&mut self, state: CoreState) {
        self.state = state.clone();

        info!("set_state called");

        if let Some(callback) = &self.callback {
            info!("callback found");
            callback.on_state_change(state);
        }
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
        let model_path = self.transcription_manager.whisper_model_path.clone();
        let whisper_context = self.transcription_manager.get_whisper_context();
        self.runtime.spawn(async move {
            if let Err(e) =
                TranscriptionManager::warm_up_with_context(&model_path, whisper_context).await
            {
                info!("Failed to warm up transcription manager: {}", e);
            }
        });

        let future =
            self.recording_manager
                .start_audio_capture(None, stop_token.clone(), audio_sender);
        self.runtime.block_on(future).unwrap();

        self.stop_token = Some(stop_token);
        self.audio_receiver = Some(audio_receiver);
        self.set_state(CoreState::Recording);
    }

    pub fn stop_recording(&mut self) {
        info!("Core: stop_recording called");
        let future = self.recording_manager.stop_audio_capture();
        self.runtime.block_on(future).unwrap();
        self.stop_token = None;
        self.audio_receiver = None;
        self.set_state(CoreState::Idle);
    }

    pub fn start_transcribing(&mut self) {
        info!("Core: start_transcribing called");
        self.set_state(CoreState::Transcribing);

        let sender_future = self.transcription_manager.get_audio_sender();
        let _sender = self.runtime.block_on(sender_future);

        // start the transcription pipeline
        let future = self.transcription_manager.start_transcription_pipeline();
        if let Err(e) = self.runtime.block_on(future) {
            info!("Failed to start transcription pipeline: {}", e);
        }
    }

    pub fn set_callback(&mut self, callback: Arc<dyn CoreCallback>) {
        self.callback = Some(callback.clone());
        
        let callback_clone1 = callback.clone();
        self.transcription_manager.set_callback(move |result| {
            callback_clone1.on_transcription_result(result);
        });
        
        let callback_clone2 = callback.clone();
        self.recording_manager.set_audio_level_callback(move |audio_level| {
            callback_clone2.on_audio_level(audio_level);
        })
    }
}

pub trait CoreCallback: Send + Sync {
    fn on_state_change(&self, new_state: CoreState);
    fn on_transcription_result(&self, result: Option<TranscriptionResult>);
    fn on_audio_level(&self, payload: f32);
}
