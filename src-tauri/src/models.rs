use anyhow::Result;
use std::path::PathBuf;
use std::{env, fs};

pub enum PyannoteModel {
    Segmentation,
}

pub async fn get_bundled_model_path(_model_type: PyannoteModel) -> Result<PathBuf> {
    // write segmentation model to temp file
    static MODEL_BYTES: &[u8] = include_bytes!("../resources/segmentation-3.0.onnx");
    let temp_dir = env::temp_dir();
    let path = temp_dir.join("localwhisper_segmentation-3.0.onnx");
    if !path.exists() {
        fs::write(&path, MODEL_BYTES)?;
    }
    Ok(path)
}
