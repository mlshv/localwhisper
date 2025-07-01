use serde::Serialize;

#[derive(Serialize, Clone, Debug)]
pub struct AudioTimestamp {
    /// System time when audio was captured
    pub system_time: std::time::SystemTime,
    /// Hardware timestamp in nanoseconds (if available)
    pub hardware_time_ns: Option<u64>,
    /// Sample position/frame count from stream start
    pub sample_position: Option<u64>,
}

impl AudioTimestamp {
    /// Create timestamp from cpal InputStreamTimestamp
    pub fn from_cpal(timestamp: &cpal::InputStreamTimestamp, sample_position: u64) -> Self {
        Self {
            system_time: std::time::SystemTime::now(),
            hardware_time_ns: Some(
                timestamp
                    .capture
                    .duration_since(&timestamp.capture)
                    .unwrap_or_default()
                    .as_nanos() as u64,
            ),
            sample_position: Some(sample_position),
        }
    }
}

#[derive(Serialize, Clone)]
pub struct RawAudio {
    pub data: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    pub device_name: String,
    pub timestamp: AudioTimestamp,
}
