//! Append-safe AAC (ADTS) writer spec and TDD scaffold.

use anyhow::Result;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write, Seek};
use std::path::{Path, PathBuf};
use serde::{Serialize, Deserialize};
use serde_json;
use super::aac_encoder::AacEncoder;

#[derive(Debug, Serialize, Deserialize)]
pub struct SidecarMetadata {
    pub sample_rate: u32,
    pub channels: u16,
    pub codec: String,
    pub offsets: Vec<u64>,
}

#[derive(Debug)]
pub struct AdtsWriterSpec {
    writer: BufWriter<File>,
    path: PathBuf,
    sample_rate: u32,
    channels: u16,
    metadata: SidecarMetadata,
    frame_count: u64,
    encoder: AacEncoder,
}

impl AdtsWriterSpec {
    pub fn open_append(path: &Path, sample_rate: u32, channels: u16) -> Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .write(true)
            .read(true)
            .open(path)?;
        
        let writer = BufWriter::new(file);
        
        // Load or create sidecar metadata
        let json_path = path.with_extension("json");
        let metadata = if json_path.exists() {
            let json_content = std::fs::read_to_string(&json_path)?;
            serde_json::from_str(&json_content)?
        } else {
            SidecarMetadata {
                sample_rate,
                channels,
                codec: "aac".to_string(),
                offsets: Vec::new(),
            }
        };
        
        let encoder = AacEncoder::new(sample_rate, channels)?;
        
        Ok(Self {
            writer,
            path: path.to_path_buf(),
            sample_rate,
            channels,
            metadata,
            frame_count: 0,
            encoder,
        })
    }

    pub fn write_pcm_chunk(&mut self, pcm: &[f32]) -> Result<()> {
        // Get current position for offset tracking
        let current_pos = self.writer.stream_position()?;
        self.metadata.offsets.push(current_pos);
        
        // Encode PCM to AAC using the encoder
        let aac_data = self.encoder.encode_chunk(pcm)?;
        
        // Write the encoded AAC data directly (it already includes ADTS headers)
        self.writer.write_all(&aac_data)?;
        
        self.frame_count += 1;
        
        Ok(())
    }

    pub fn fsync(&mut self) -> Result<()> {
        self.writer.flush()?;
        self.writer.get_mut().sync_all()?;
        
        // Update sidecar JSON
        let json_path = self.path.with_extension("json");
        let json_content = serde_json::to_string_pretty(&self.metadata)?;
        std::fs::write(&json_path, json_content)?;
        
        Ok(())
    }
    
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn adts_open_and_append_is_possible() {
        let tmp = std::env::temp_dir().join("test_recording.aac");
        let _ = fs::remove_file(&tmp);
        let mut writer = AdtsWriterSpec::open_append(&tmp, 48000, 2).expect("open append");
        let pcm = vec![0.0f32; 48000 * 2 / 10];
        writer.write_pcm_chunk(&pcm).expect("append");
        writer.fsync().expect("fsync");
        assert!(tmp.exists(), "file should exist");
    }
}


