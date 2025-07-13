use crate::whisper_model;
use anyhow::Result;
use std::path::PathBuf;
use tracing::{error, info};

pub struct StorageManager {
    pub is_whisper_model_downloaded: bool,
    storage_dir: PathBuf,
    models_dir: PathBuf,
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
        let mut is_whisper_model_downloaded = model_files
            .iter()
            .any(|f| f == "ggml-large-v3-turbo.bin");
        if !is_whisper_model_downloaded {
            if let Some(src_path) = whisper_model::cached_model_path() {
                let dest_path = models_dir.join("ggml-large-v3-turbo.bin");
                std::fs::copy(&src_path, &dest_path)?;
                info!("found whisper model in cache and copied to {}", dest_path.display());
                is_whisper_model_downloaded = true;
            }
        }

        Ok(Self {
            storage_dir: storage_dir.clone(),
            models_dir,
            is_whisper_model_downloaded,
        })
    }

    pub fn get_whisper_model_path(&self) -> String {
        self.models_dir.join("ggml-large-v3-turbo.bin").to_str().unwrap().to_string()
    }

    pub fn download_whisper_model(&self) -> Result<()> {
        info!("Downloading whisper model into {}", self.models_dir.display());
        let src_path = whisper_model::download_whisper_model()?;
        let dest_path = self.models_dir.join("ggml-large-v3-turbo.bin");
        std::fs::copy(&src_path, &dest_path)?;
        Ok(())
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
