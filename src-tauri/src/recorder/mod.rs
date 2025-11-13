pub mod file_writer; // append-safe AAC ADTS writer (spec)
pub mod remux; // ADTS → M4A remux (spec)
pub mod aac_encoder; // AAC encoding using CoreAudio/FFmpeg

// Placeholder types for TDD scaffolding
#[derive(Debug, Clone)]
pub struct RecordingSessionMeta {
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: &'static str, // "aac"
}


