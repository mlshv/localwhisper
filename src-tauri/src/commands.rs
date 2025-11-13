// UI command data structures
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AudioSourceConfig {
    pub source_type: String, // "microphone" or "system_audio"
    pub device_id: Option<String>,
    pub echo_cancellation: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecordingEntry {
    pub id: String,
    pub name: String, 
    pub path: String,
    pub duration_seconds: f64,
    pub created_at: String,
    pub source_type: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AudioSourceInfo {
    pub name: String,
    pub source_type: String, // "microphone" or "system_audio"
    pub device_id: Option<String>,
    pub is_default: bool,
}

// UI Commands for Agent G
#[tauri::command]
pub async fn start_audio_source(config: AudioSourceConfig) -> Result<serde_json::Value, String> {
    // Mock implementation for testing - will be expanded to real implementation
    Ok(serde_json::json!({
        "success": true,
        "source_type": config.source_type,
        "echo_cancellation": config.echo_cancellation,
        "recording_id": format!("rec_{}", chrono::Utc::now().timestamp())
    }))
}

#[tauri::command]
pub async fn stop_audio_source() -> Result<serde_json::Value, String> {
    // Mock implementation for testing
    Ok(serde_json::json!({
        "success": true,
        "stopped_recording_id": format!("rec_{}", chrono::Utc::now().timestamp())
    }))
}

#[tauri::command]
pub async fn list_recordings() -> Result<serde_json::Value, String> {
    // Mock implementation - returns sample recordings for testing
    let recordings = vec![
        RecordingEntry {
            id: "test-recording-1".to_string(),
            name: "Sample Meeting".to_string(),
            path: "/tmp/recording1.m4a".to_string(),
            duration_seconds: 125.5,
            created_at: "2024-01-15T10:30:00Z".to_string(),
            source_type: "microphone".to_string(),
        },
        RecordingEntry {
            id: "test-recording-2".to_string(),
            name: "System Audio Capture".to_string(),
            path: "/tmp/recording2.m4a".to_string(),
            duration_seconds: 67.2,
            created_at: "2024-01-15T09:15:00Z".to_string(),
            source_type: "system_audio".to_string(),
        }
    ];
    
    Ok(serde_json::json!({
        "recordings": recordings
    }))
}

#[tauri::command]
pub async fn transcribe_recording(recording_id: String) -> Result<serde_json::Value, String> {
    // Mock implementation using the transcription service
    let start_time = std::time::Instant::now();
    
    // In real implementation, would look up the recording file and transcribe it
    let transcription_text = format!("Test transcription for recording {}", recording_id);
    
    let processing_time = start_time.elapsed().as_millis();
    
    Ok(serde_json::json!({
        "success": true,
        "recording_id": recording_id,
        "transcription_text": transcription_text,
        "processing_time_ms": processing_time
    }))
}

#[tauri::command]
pub async fn export_recording_to_m4a(_recording_id: String, export_path: String) -> Result<serde_json::Value, String> {
    // Mock implementation - in real version would use recorder::remux
    let file_size = 1024 * 512; // Mock file size
    
    Ok(serde_json::json!({
        "success": true,
        "export_path": export_path,
        "file_size_bytes": file_size
    }))
}

#[tauri::command]
pub async fn get_available_audio_sources() -> Result<serde_json::Value, String> {
    // Mock implementation - returns available audio sources
    let sources = vec![
        AudioSourceInfo {
            name: "Built-in Microphone".to_string(),
            source_type: "microphone".to_string(),
            device_id: Some("builtin_mic".to_string()),
            is_default: true,
        },
        AudioSourceInfo {
            name: "System Audio".to_string(),
            source_type: "system_audio".to_string(),
            device_id: None,
            is_default: false,
        }
    ];
    
    Ok(serde_json::json!({
        "sources": sources
    }))
}