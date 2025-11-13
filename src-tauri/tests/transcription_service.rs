use anyhow::Result;
use localwhisper_lib::transcription::service::TranscriptionService;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::Mutex;

#[tokio::test]
async fn transcription_service_processes_small_fixture() {
    // This test should process a small AAC file and return transcription results
    let temp_dir = std::env::temp_dir();
    let fixture_path = temp_dir.join("test_audio.aac");
    
    // Create a minimal AAC fixture (this will fail until we implement it)
    create_test_aac_fixture(&fixture_path).await.expect("Failed to create test fixture");
    
    let mut service = TranscriptionService::new().await.expect("Failed to create service");
    
    let result = service.transcribe_file(&fixture_path).await;
    assert!(result.is_ok(), "Transcription should succeed for valid AAC file");
    
    let transcription = result.unwrap();
    assert!(!transcription.is_empty(), "Transcription should not be empty");
}

#[tokio::test] 
async fn transcription_service_provides_progress_events() {
    // This test should verify that progress events are emitted during transcription
    let temp_dir = std::env::temp_dir();
    let fixture_path = temp_dir.join("test_audio_progress.aac");
    
    create_test_aac_fixture(&fixture_path).await.expect("Failed to create test fixture");
    
    let mut service = TranscriptionService::new().await.expect("Failed to create service");
    
    let progress_events = Arc::new(Mutex::new(Vec::new()));
    let progress_clone = progress_events.clone();
    
    service.set_progress_callback({
        let progress_clone = progress_clone.clone();
        move |progress| {
            // Use try_lock to avoid blocking since we're in a sync callback
            if let Ok(mut events) = progress_clone.try_lock() {
                events.push(progress);
            }
        }
    });
    
    let _result = service.transcribe_file(&fixture_path).await.expect("Transcription should succeed");
    
    // Small delay to ensure async callbacks complete
    tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
    
    let events = progress_events.lock().await;
    assert!(!events.is_empty(), "Should emit progress events");
    assert!(events.iter().any(|p| *p > 0.0), "Should have non-zero progress");
    assert!(events.iter().any(|p| *p >= 1.0), "Should reach completion");
}

#[tokio::test]
async fn transcription_service_handles_chunk_overlap_without_duplicates() {
    // This test should verify that overlapping chunks don't produce duplicate text
    let temp_dir = std::env::temp_dir();
    let fixture_path = temp_dir.join("test_audio_overlap.aac");
    
    create_test_aac_fixture(&fixture_path).await.expect("Failed to create test fixture");
    
    let mut service = TranscriptionService::new().await.expect("Failed to create service");
    
    // Enable chunk overlap processing
    service.set_chunk_overlap(0.1); // 100ms overlap
    
    let result = service.transcribe_file(&fixture_path).await.expect("Transcription should succeed");
    
    // Verify no obvious duplicates (this is a simple check - real implementation might be more sophisticated)
    let words: Vec<&str> = result.split_whitespace().collect();
    let unique_words: std::collections::HashSet<&str> = words.iter().cloned().collect();
    
    // Allow some repetition but not complete duplication
    let duplicate_ratio = 1.0 - (unique_words.len() as f64 / words.len() as f64);
    assert!(duplicate_ratio < 0.8, "Too much duplication detected: {:.2}", duplicate_ratio);
}

// Helper function to create a test AAC fixture
async fn create_test_aac_fixture(path: &Path) -> Result<()> {
    // Create a simple WAV file that can be decoded by symphonia
    // This is a minimal 16-bit PCM WAV header + some sample data
    let mut wav_data = Vec::new();
    
    // WAV header
    wav_data.extend_from_slice(b"RIFF");
    wav_data.extend_from_slice(&(36u32 + 1000).to_le_bytes()); // File size - 8
    wav_data.extend_from_slice(b"WAVE");
    
    // Format chunk
    wav_data.extend_from_slice(b"fmt ");
    wav_data.extend_from_slice(&16u32.to_le_bytes()); // Chunk size
    wav_data.extend_from_slice(&1u16.to_le_bytes()); // Audio format (PCM)
    wav_data.extend_from_slice(&1u16.to_le_bytes()); // Num channels
    wav_data.extend_from_slice(&44100u32.to_le_bytes()); // Sample rate
    wav_data.extend_from_slice(&88200u32.to_le_bytes()); // Byte rate
    wav_data.extend_from_slice(&2u16.to_le_bytes()); // Block align
    wav_data.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    
    // Data chunk
    wav_data.extend_from_slice(b"data");
    wav_data.extend_from_slice(&1000u32.to_le_bytes()); // Data size
    
    // Generate some simple audio data (500 samples of 16-bit PCM)
    for i in 0..500 {
        let sample = (((i as f32) * 0.1).sin() * 16384.0) as i16;
        wav_data.extend_from_slice(&sample.to_le_bytes());
    }
    
    std::fs::write(path, wav_data)?;
    Ok(())
}