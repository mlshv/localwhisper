use anyhow::Result;
use hf_hub::{api::sync::Api, Cache, Repo, RepoType};
use std::path::PathBuf;
use tracing::info;

// As we only support one model for now, we can hardcode the model name
// and other parameters. In the future, we can pass them as arguments.
const MODEL_NAME: &str = "ggml-large-v3-turbo.bin";
const REPO_ID: &str = "ggerganov/whisper.cpp";
const REPO_REVISION: &str = "main";

pub fn download_whisper_model() -> Result<PathBuf> {
    let api = Api::new()?;
    let repo = Repo::with_revision(
        REPO_ID.to_string(),
        RepoType::Model,
        REPO_REVISION.to_string(),
    );

    let cache = Cache::default();
    let cache_repo = cache.repo(repo.clone());

    if let Some(model_path) = cache_repo.get(MODEL_NAME) {
        info!("model found at {:?}", model_path);
        return Ok(model_path);
    }

    let api_repo = api.repo(repo);

    info!("downloading model {:?}", MODEL_NAME);
    let model = api_repo.get(MODEL_NAME)?;

    info!("model downloaded {}", MODEL_NAME);

    return Ok(model);
}

pub fn cached_model_path() -> Option<PathBuf> {
    let repo = Repo::with_revision(
        REPO_ID.to_string(),
        RepoType::Model,
        REPO_REVISION.to_string(),
    );
    let cache = Cache::default();
    let cache_repo = cache.repo(repo);
    cache_repo.get(MODEL_NAME)
}