use localwhisper_lib::recorder::file_writer::AdtsWriterSpec;
use localwhisper_lib::recorder::remux::remux_adts_to_m4a;
use std::fs;

#[test]
fn red_append_safe_adts_writer() {
    let path = std::env::temp_dir().join("writer_spec.aac");
    let _ = std::fs::remove_file(&path);
    let mut w = AdtsWriterSpec::open_append(&path, 44100, 2).unwrap();
    let pcm = vec![0.0f32; 44100 / 5 * 2];
    w.write_pcm_chunk(&pcm).unwrap();
    w.fsync().unwrap();
    assert!(path.exists());
}

#[test]
fn red_adts_writer_creates_valid_aac_file() {
    let path = std::env::temp_dir().join("test_valid_adts.aac");
    let _ = fs::remove_file(&path);
    
    let mut writer = AdtsWriterSpec::open_append(&path, 48000, 2).unwrap();
    let pcm = vec![0.1f32; 48000 * 2]; // 1 second of audio
    writer.write_pcm_chunk(&pcm).unwrap();
    writer.fsync().unwrap();
    
    // Check that file exists and has reasonable size (not just empty)
    assert!(path.exists());
    let metadata = fs::metadata(&path).unwrap();
    assert!(metadata.len() > 100, "File should contain actual AAC data");
    
    // Check ADTS header signature
    let data = fs::read(&path).unwrap();
    assert!(data.len() >= 7, "File too small for ADTS header");
    assert_eq!(data[0], 0xFF, "ADTS sync word high byte");
    assert_eq!(data[1] & 0xF0, 0xF0, "ADTS sync word low nibble");
}

#[test]
fn red_adts_writer_appends_to_existing_file() {
    let path = std::env::temp_dir().join("test_append_adts.aac");
    let _ = fs::remove_file(&path);
    
    // Write initial data
    {
        let mut writer = AdtsWriterSpec::open_append(&path, 44100, 1).unwrap();
        let pcm = vec![0.1f32; 4410]; // 0.1 second
        writer.write_pcm_chunk(&pcm).unwrap();
        writer.fsync().unwrap();
    }
    
    let initial_size = fs::metadata(&path).unwrap().len();
    
    // Append more data
    {
        let mut writer = AdtsWriterSpec::open_append(&path, 44100, 1).unwrap();
        let pcm = vec![0.2f32; 4410]; // Another 0.1 second
        writer.write_pcm_chunk(&pcm).unwrap();
        writer.fsync().unwrap();
    }
    
    let final_size = fs::metadata(&path).unwrap().len();
    assert!(final_size > initial_size, "File should grow when appending");
    
    // Verify the file still has valid ADTS structure
    let data = fs::read(&path).unwrap();
    assert_eq!(data[0], 0xFF);
    assert_eq!(data[1] & 0xF0, 0xF0);
}

#[test]
fn red_adts_writer_handles_multiple_chunks() {
    let path = std::env::temp_dir().join("test_multi_chunk_adts.aac");
    let _ = fs::remove_file(&path);
    
    let mut writer = AdtsWriterSpec::open_append(&path, 48000, 2).unwrap();
    
    // Write multiple small chunks
    for i in 0..10 {
        let value = (i as f32) * 0.1;
        let pcm = vec![value; 2048]; // Small chunks
        writer.write_pcm_chunk(&pcm).unwrap();
    }
    
    writer.fsync().unwrap();
    
    assert!(path.exists());
    let size = fs::metadata(&path).unwrap().len();
    assert!(size > 1000, "Multiple chunks should produce reasonable file size");
}

#[test]
fn red_adts_writer_fsync_ensures_durability() {
    let path = std::env::temp_dir().join("test_fsync_adts.aac");
    let _ = fs::remove_file(&path);
    
    let mut writer = AdtsWriterSpec::open_append(&path, 44100, 2).unwrap();
    let pcm = vec![0.5f32; 8820]; // 0.1 second at 44.1kHz stereo
    
    writer.write_pcm_chunk(&pcm).unwrap();
    // After write but before fsync, data might be in buffer
    
    writer.fsync().unwrap();
    // After fsync, data must be on disk
    
    // Simulate crash by dropping writer without clean shutdown
    drop(writer);
    
    // File should still exist with data
    assert!(path.exists());
    let size = fs::metadata(&path).unwrap().len();
    assert!(size > 100, "fsync should ensure data is written");
}

#[test]
fn red_adts_writer_creates_sidecar_json() {
    let aac_path = std::env::temp_dir().join("test_sidecar.aac");
    let json_path = std::env::temp_dir().join("test_sidecar.json");
    let _ = fs::remove_file(&aac_path);
    let _ = fs::remove_file(&json_path);
    
    let mut writer = AdtsWriterSpec::open_append(&aac_path, 48000, 2).unwrap();
    let pcm = vec![0.3f32; 9600]; // 0.1 second
    writer.write_pcm_chunk(&pcm).unwrap();
    writer.fsync().unwrap();
    
    // Check sidecar JSON exists
    assert!(json_path.exists(), "Sidecar JSON should be created");
    
    // Verify JSON content
    let json_content = fs::read_to_string(&json_path).unwrap();
    let metadata: serde_json::Value = serde_json::from_str(&json_content).unwrap();
    
    assert_eq!(metadata["sample_rate"], 48000);
    assert_eq!(metadata["channels"], 2);
    assert_eq!(metadata["codec"], "aac");
    assert!(metadata["offsets"].is_array());
}

#[test]
fn red_remux_creates_valid_m4a() {
    let aac_path = std::env::temp_dir().join("test_remux_input.aac");
    let m4a_path = std::env::temp_dir().join("test_remux_output.m4a");
    let _ = fs::remove_file(&aac_path);
    let _ = fs::remove_file(&m4a_path);
    
    // Create a valid ADTS file first
    {
        let mut writer = AdtsWriterSpec::open_append(&aac_path, 44100, 2).unwrap();
        let pcm = vec![0.2f32; 44100 * 2]; // 1 second
        writer.write_pcm_chunk(&pcm).unwrap();
        writer.fsync().unwrap();
    }
    
    // Remux to m4a
    remux_adts_to_m4a(&aac_path, &m4a_path).unwrap();
    
    assert!(m4a_path.exists(), "M4A file should be created");
    let m4a_size = fs::metadata(&m4a_path).unwrap().len();
    assert!(m4a_size > 100, "M4A file should have content");
    
    // Check M4A header (ftyp box)
    let data = fs::read(&m4a_path).unwrap();
    assert!(data.len() >= 8);
    assert_eq!(&data[4..8], b"ftyp", "Should have ftyp box");
}

#[test]
fn red_remux_preserves_duration() {
    let aac_path = std::env::temp_dir().join("test_duration_input.aac");
    let m4a_path = std::env::temp_dir().join("test_duration_output.m4a");
    let _ = fs::remove_file(&aac_path);
    let _ = fs::remove_file(&m4a_path);
    
    // Create ADTS with known duration
    {
        let mut writer = AdtsWriterSpec::open_append(&aac_path, 48000, 1).unwrap();
        // Write exactly 2 seconds of audio
        for _ in 0..20 {
            let pcm = vec![0.1f32; 4800]; // 0.1 second chunks
            writer.write_pcm_chunk(&pcm).unwrap();
        }
        writer.fsync().unwrap();
    }
    
    remux_adts_to_m4a(&aac_path, &m4a_path).unwrap();
    
    // We can't easily check duration without parsing M4A
    // but we can check that file size is reasonable
    let aac_size = fs::metadata(&aac_path).unwrap().len();
    let m4a_size = fs::metadata(&m4a_path).unwrap().len();
    
    // M4A should be similar size (might be slightly larger due to container)
    assert!(m4a_size > aac_size / 2, "M4A shouldn't lose much data");
    assert!(m4a_size < aac_size * 2, "M4A shouldn't be much larger");
}

#[test]
fn red_remux_handles_large_files() {
    let aac_path = std::env::temp_dir().join("test_large_input.aac");
    let m4a_path = std::env::temp_dir().join("test_large_output.m4a");
    let _ = fs::remove_file(&aac_path);
    let _ = fs::remove_file(&m4a_path);
    
    // Create a larger file
    {
        let mut writer = AdtsWriterSpec::open_append(&aac_path, 44100, 2).unwrap();
        // Write 10 seconds worth
        for _ in 0..100 {
            let pcm = vec![0.05f32; 8820]; // 0.1 second chunks
            writer.write_pcm_chunk(&pcm).unwrap();
        }
        writer.fsync().unwrap();
    }
    
    let aac_size = fs::metadata(&aac_path).unwrap().len();
    assert!(aac_size > 10000, "Should have substantial AAC data");
    
    remux_adts_to_m4a(&aac_path, &m4a_path).unwrap();
    
    assert!(m4a_path.exists());
    let m4a_size = fs::metadata(&m4a_path).unwrap().len();
    assert!(m4a_size > 10000, "M4A should preserve the data");
}

#[test]
fn red_remux_error_on_invalid_input() {
    let invalid_path = std::env::temp_dir().join("test_invalid.aac");
    let m4a_path = std::env::temp_dir().join("test_invalid_output.m4a");
    let _ = fs::remove_file(&invalid_path);
    let _ = fs::remove_file(&m4a_path);
    
    // Create invalid file
    fs::write(&invalid_path, b"NOT_ADTS_DATA").unwrap();
    
    // Should error on invalid input
    let result = remux_adts_to_m4a(&invalid_path, &m4a_path);
    assert!(result.is_err(), "Should fail on invalid ADTS");
    assert!(!m4a_path.exists(), "Should not create output on error");
}


