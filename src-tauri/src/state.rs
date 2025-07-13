use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;
use ts_rs::TS;

use crate::core::CoreState;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize, Debug, TS)]
#[ts(export)]
pub struct AppState {
    pub core_state: CoreState,
    pub selected_input_device: Option<String>,
    pub input_devices: Vec<String>,
    pub transcription: Option<String>,
    pub is_whisper_model_downloaded: bool,
    pub is_a11y_allowed: bool,
    pub whisper_model_download_progress: u8,
}

impl AppState {
    pub async fn emit(self_arc: &State<'_, Mutex<Self>>, app: &AppHandle) {
        let snapshot = {
            let inner = self_arc.lock().await;
            inner.clone()
        };
        let _ = app.emit("state_update", snapshot);
    }

    pub async fn set(
        self_arc: &State<'_, Mutex<Self>>,
        app: &AppHandle,
        f: impl FnOnce(&mut Self),
    ) {
        {
            let mut inner = self_arc.lock().await;
            f(&mut inner);
        }

        Self::emit(self_arc, app).await;
    }

    pub async fn get<R>(self_arc: &State<'_, Mutex<Self>>, f: impl FnOnce(&Self) -> R) -> R {
        let inner = self_arc.lock().await;
        f(&inner)
    }

    pub async fn get_state(self_arc: &State<'_, Mutex<Self>>) -> Self {
        let inner = self_arc.lock().await;
        inner.clone()
    }
}
