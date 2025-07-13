use crate::whisper_model;
use anyhow::Result;
use futures_util::StreamExt;
use hf_hub::{api::sync::Api, Repo, RepoType};
use std::path::PathBuf;
use tokio::fs::File;
use tokio::io::AsyncWriteExt;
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

        // clean up partial downloads
        let partial_downloads = StorageManager::list_files(&models_dir)
            .into_iter()
            .filter(|f| f.ends_with(".part"))
            .collect::<Vec<String>>();

        for file in partial_downloads {
            let path = models_dir.join(file);
            info!("Removing partial download: {}", path.display());
            if let Err(e) = std::fs::remove_file(&path) {
                error!("Failed to remove partial download: {}", e);
            }
        }

        let model_files = StorageManager::list_files(&models_dir);
        let mut is_whisper_model_downloaded =
            model_files.iter().any(|f| f == "ggml-large-v3-turbo.bin");
        if !is_whisper_model_downloaded {
            if let Some(src_path) = whisper_model::cached_model_path() {
                let dest_path = models_dir.join("ggml-large-v3-turbo.bin");
                std::fs::copy(&src_path, &dest_path)?;
                info!(
                    "found whisper model in cache {} and copied to {}",
                    src_path.to_str().unwrap(),
                    dest_path.display()
                );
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
        self.models_dir
            .join("ggml-large-v3-turbo.bin")
            .to_str()
            .unwrap()
            .to_string()
    }

    pub async fn download_whisper_model<F>(&self, on_progress: F) -> Result<()>
    where
        F: Fn(u64, u64) + Send + Sync + 'static,
    {
        info!(
            "Downloading whisper model into {}",
            self.models_dir.display()
        );

        let api = Api::new()?;
        let repo = Repo::with_revision(
            "ggerganov/whisper.cpp".to_string(),
            RepoType::Model,
            "main".to_string(),
        );
        let url = api.repo(repo).url("ggml-large-v3-turbo.bin");

        let response = reqwest::get(&url).await?;
        let total_size = response
            .content_length()
            .ok_or_else(|| anyhow::anyhow!("Failed to get content length"))?;

        let partial_dest_path = self.models_dir.join("ggml-large-v3-turbo.bin.part");
        let mut dest = File::create(&partial_dest_path).await?;
        let mut stream = response.bytes_stream();
        let mut downloaded: u64 = 0;

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            dest.write_all(&chunk).await?;
            downloaded += chunk.len() as u64;
            on_progress(downloaded, total_size);
        }

        let final_dest_path = self.models_dir.join("ggml-large-v3-turbo.bin");
        tokio::fs::rename(partial_dest_path, &final_dest_path).await?;

        info!("Whisper model downloaded successfully.");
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
