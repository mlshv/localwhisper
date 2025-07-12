use anyhow::Result;
use std::path::PathBuf;
use tracing::{error, info};

pub struct StorageManager {
    pub is_whisper_model_downloaded: bool,
    storage_dir: PathBuf,
}

impl StorageManager {
    pub fn new(storage_dir: &PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&storage_dir)?;
        if let Err(e) = std::fs::read_dir(&storage_dir) {
            return Err(anyhow::anyhow!("Failed to read storage directory: {}", e));
        }

        info!(
            "StorageManager initialized, storage directory: {}",
            storage_dir.to_str().expect("Invalid storage_dir path")
        );

        let models_dir = storage_dir.join("models");
        std::fs::create_dir_all(&models_dir)?;
        let model_files = StorageManager::list_files(&models_dir);
        let is_whisper_model_downloaded =
            model_files.iter().any(|f| f == "ggml-large-v3-turbo.bin");

        Ok(Self {
            storage_dir: storage_dir.clone(),
            is_whisper_model_downloaded,
        })
    }

    fn list_files(dir: &PathBuf) -> Vec<String> {
        match std::fs::read_dir(dir) {
            Ok(files) => files
                .filter_map(|f| f.ok())
                .map(|f| f.file_name())
                .filter_map(|p| p.to_str().map(|s| s.to_string()))
                .collect(),
            Err(e) => {
                error!("Failed to list files in {}: {}", dir.to_str().unwrap(), e);
                Vec::new()
            }
        }
    }
}
