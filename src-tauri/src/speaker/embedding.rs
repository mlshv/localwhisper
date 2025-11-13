use anyhow::{Context, Result};
use ndarray::Array2;
use ort::session::Session;
use std::path::{Path, PathBuf};
use super::ort_session::create_ort_session;

#[derive(Debug)]
pub struct EmbeddingExtractor {
    session: Session,
}

impl EmbeddingExtractor {
    pub fn new<P: AsRef<Path>>(model_path: P) -> Result<Self> {
        let session = create_ort_session(&model_path)?;
        Ok(Self { session })
    }

    pub fn new_bundled() -> Result<Self> {
        let model_path = Self::get_bundled_model_path()?;
        let session = create_ort_session(&model_path)?;
        Ok(Self { session })
    }

    fn get_bundled_model_path() -> Result<PathBuf> {
        // Write model to temp file
        static MODEL_BYTES: &[u8] = include_bytes!("../../resources/wespeaker_en_voxceleb_CAM++.onnx");
        
        let temp_dir = std::env::temp_dir();
        let model_path = temp_dir.join("localwhisper_wespeaker.onnx");
        
        if !model_path.exists() {
            std::fs::write(&model_path, MODEL_BYTES)
                .context("Failed to write WeSpeaker model to temp file")?;
        }
        
        Ok(model_path)
    }
    
    pub fn compute(&mut self, samples: &[f32]) -> Result<impl Iterator<Item = f32>> {
        let features: Array2<f32> = knf_rs::compute_fbank(samples)
            .map_err(anyhow::Error::msg)
            .context("compute_fbank failed")?;
        let features = features.insert_axis(ndarray::Axis(0)); // Add batch dimension
        let inputs = ort::inputs! ["feats" => features.view()]?;

        let ort_outs = self.session.run(inputs)?;
        let ort_out = ort_outs
            .get("embs")
            .context("Output tensor not found")?
            .try_extract_tensor::<f32>()
            .context("Failed to extract tensor")?;

        // Collect the tensor data into a Vec to own it
        let embeddings: Vec<f32> = ort_out.iter().copied().collect();

        // Return an iterator over the Vec
        Ok(embeddings.into_iter())
    }
}