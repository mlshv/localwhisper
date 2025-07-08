use anyhow;
use std::{collections::VecDeque, path::PathBuf};
use vad_rs::{Vad, VadStatus};
use tracing::debug;

#[derive(Clone, Copy, Debug, Default)]
pub enum VadSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

impl VadSensitivity {
    pub fn min_speech_ratio(&self) -> f32 {
        match self {
            VadSensitivity::Low => 0.01,    // 1% of frames must be speech
            VadSensitivity::Medium => 0.05, // 5% of frames must be speech
            VadSensitivity::High => 0.2,    // 20% of frames must be speech
        }
    }
}

#[derive(Clone)]
pub enum VadEngineEnum {
    Silero,
}

pub trait VadEngine: Send {
    fn is_voice_segment(&mut self, audio_chunk: &[f32]) -> anyhow::Result<bool>;
    fn set_sensitivity(&mut self, sensitivity: VadSensitivity);
    fn audio_type(&mut self, audio_chunk: &[f32]) -> anyhow::Result<VadStatus>;
    fn get_min_speech_ratio(&self) -> f32;
}

const FRAME_HISTORY: usize = 10; // Number of frames to consider for decision
const SPEECH_THRESHOLD: f32 = 0.5;
const SILENCE_THRESHOLD: f32 = 0.35;
const SPEECH_FRAME_THRESHOLD: usize = 3; // Minimum number of frames above SPEECH_THRESHOLD to consider as speech

pub fn create_vad_engine(engine: VadEngineEnum) -> anyhow::Result<Box<dyn VadEngine>> {
    match engine {
        VadEngineEnum::Silero => {
            let silero_vad = SileroVad::new()?;
            Ok(Box::new(silero_vad))
        }
    }
}

pub struct SileroVad {
    vad: Vad,
    prob_history: VecDeque<f32>,
    sensitivity: VadSensitivity,
}

unsafe impl Send for SileroVad {}

impl SileroVad {
    pub fn new() -> anyhow::Result<Self> {
        let model_path = Self::get_bundled_model_path()?;
        let vad = Vad::new(model_path, 16000)
            .map_err(|e| anyhow::anyhow!("Vad creation error: {}", e))?;
        Ok(Self {
            vad,
            prob_history: VecDeque::with_capacity(FRAME_HISTORY),
            sensitivity: VadSensitivity::Medium,
        })
    }

    fn get_bundled_model_path() -> anyhow::Result<PathBuf> {
        // write model to temp file
        static MODEL_BYTES: &[u8] = include_bytes!("../../resources/silero_vad.onnx");
        
        let temp_dir = std::env::temp_dir();
        let model_path = temp_dir.join("localwhisper_silero_vad.onnx");
        
        if !model_path.exists() {
            std::fs::write(&model_path, MODEL_BYTES)
                .map_err(|e| anyhow::anyhow!("failed to write model to temp: {}", e))?;
        }
        
        Ok(model_path)
    }

    fn update_status(&mut self, prob: f32) -> VadStatus {
        self.prob_history.push_back(prob);
        if self.prob_history.len() > FRAME_HISTORY {
            self.prob_history.pop_front();
        }

        let speech_frames = self
            .prob_history
            .iter()
            .filter(|&&p| p > SPEECH_THRESHOLD)
            .count();
        let silence_frames = self
            .prob_history
            .iter()
            .filter(|&&p| p < SILENCE_THRESHOLD)
            .count();

        if speech_frames >= SPEECH_FRAME_THRESHOLD {
            VadStatus::Speech
        } else if silence_frames > self.prob_history.len() / 2 {
            VadStatus::Silence
        } else {
            VadStatus::Unknown
        }
    }

    fn get_threshold(&self) -> f32 {
        match self.sensitivity {
            VadSensitivity::Low => 0.7,
            VadSensitivity::Medium => 0.5,
            VadSensitivity::High => 0.3,
        }
    }
}

impl VadEngine for SileroVad {
    fn is_voice_segment(&mut self, audio_chunk: &[f32]) -> anyhow::Result<bool> {
        const CHUNK_SIZE: usize = 1600; // 100 milliseconds

        let threshold = self.get_threshold();

        let mut chunk_data: Vec<f32> = audio_chunk.to_vec();
        chunk_data.resize(CHUNK_SIZE, 0.0);

        let result = self.vad.compute(&chunk_data).map_err(|e| {
            debug!("SileroVad Error computing VAD: {}", e);
            anyhow::anyhow!("Vad compute error: {}", e)
        })?;

        let status = self.update_status(result.prob);

        Ok(status == VadStatus::Speech && result.prob > threshold)
    }

    fn audio_type(&mut self, audio_chunk: &[f32]) -> anyhow::Result<VadStatus> {
        const CHUNK_SIZE: usize = 1600; // 100 milliseconds

        let threshold = self.get_threshold();

        let mut chunk_data: Vec<f32> = audio_chunk.to_vec();
        chunk_data.resize(CHUNK_SIZE, 0.0);

        let result = self.vad.compute(&chunk_data).map_err(|e| {
            debug!("SileroVad Error computing VAD: {}", e);
            anyhow::anyhow!("Vad compute error: {}", e)
        })?;

        let status = self.update_status(result.prob);

        if status == VadStatus::Speech && result.prob > threshold {
            return Ok(VadStatus::Speech);
        }

        match status {
            VadStatus::Unknown => Ok(VadStatus::Unknown),
            // this is super misleading
            _ => Ok(VadStatus::Silence),
        }
    }

    fn set_sensitivity(&mut self, sensitivity: VadSensitivity) {
        self.sensitivity = sensitivity;
    }

    fn get_min_speech_ratio(&self) -> f32 {
        self.sensitivity.min_speech_ratio()
    }
}
