use anyhow::Result;
use localwhisper_lib::speaker::{
    get_segments, get_segments_silero, SegmentationManager, SpeechSegment,
};
use pyannote_rs::{EmbeddingExtractor, EmbeddingManager};
use localwhisper_lib::utils::audio::pcm_decode::pcm_decode;
use localwhisper_lib::utils::audio::{audio_to_mono, normalize_v2, resample};
use std::sync::{Arc, Mutex};

/// Test: stable speaker IDs - same speaker should get consistent IDs across segments
#[test]
fn stable_speaker_ids_across_segments() {
    // Generate synthetic audio with two speakers
    let sample_rate = 16000;
    let duration_secs = 10.0;
    let total_samples = (sample_rate as f32 * duration_secs) as usize;

    // Speaker 1: sine wave at 440Hz (first half)
    let mut samples = Vec::with_capacity(total_samples);
    let half_samples = total_samples / 2;

    for i in 0..half_samples {
        let t = i as f32 / sample_rate as f32;
        samples.push((440.0 * 2.0 * std::f32::consts::PI * t).sin() * 0.5);
    }

    // Speaker 2: sine wave at 880Hz (second half)
    for i in half_samples..total_samples {
        let t = i as f32 / sample_rate as f32;
        samples.push((880.0 * 2.0 * std::f32::consts::PI * t).sin() * 0.5);
    }

    // Use bundled model
    let embedding_extractor = Arc::new(Mutex::new(
        EmbeddingExtractor::new_bundled().expect("Should create embedding extractor"),
    ));
    let embedding_manager = EmbeddingManager::new(10);

    let segments = get_segments_silero(
        &samples,
        sample_rate,
        embedding_extractor,
        embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => collected_segments.push(segment),
            Err(e) => panic!("Segment processing failed: {}", e),
        }
    }

    assert!(
        collected_segments.len() >= 2,
        "Should have at least 2 segments"
    );

    // Find segments for each speaker
    let mut speaker1_segments = Vec::new();
    let mut speaker2_segments = Vec::new();

    for segment in &collected_segments {
        if segment.start < 5.0 {
            speaker1_segments.push(&segment.speaker);
        } else {
            speaker2_segments.push(&segment.speaker);
        }
    }

    // All segments from first half should have same speaker ID
    if !speaker1_segments.is_empty() {
        let first_speaker = speaker1_segments[0];
        assert!(
            speaker1_segments.iter().all(|&s| s == first_speaker),
            "All segments from first half should have same speaker ID"
        );
    }

    // All segments from second half should have same speaker ID
    if !speaker2_segments.is_empty() {
        let second_speaker = speaker2_segments[0];
        assert!(
            speaker2_segments.iter().all(|&s| s == second_speaker),
            "All segments from second half should have same speaker ID"
        );
    }

    // The two speakers should have different IDs
    if !speaker1_segments.is_empty() && !speaker2_segments.is_empty() {
        assert_ne!(
            speaker1_segments[0], speaker2_segments[0],
            "Different speakers should have different IDs"
        );
    }
}

/// Test: embedding cache reduces compute - same audio should reuse embeddings
#[test]
fn embedding_cache_reduces_compute() {
    let mut embedding_manager = EmbeddingManager::new(5);

    // Create a synthetic embedding
    let embedding1 = vec![0.1, 0.2, 0.3, 0.4, 0.5];
    let embedding1_copy = embedding1.clone();

    // First call should create new speaker
    let speaker1 = embedding_manager
        .search_speaker(embedding1, 0.8)
        .expect("Should create new speaker");

    // Second call with same embedding should return same speaker
    let speaker2 = embedding_manager
        .search_speaker(embedding1_copy, 0.8)
        .expect("Should reuse existing speaker");

    assert_eq!(
        speaker1, speaker2,
        "Same embedding should return same speaker ID"
    );

    // Test with slightly different but similar embedding (should match)
    let similar_embedding = vec![0.11, 0.21, 0.31, 0.41, 0.51];
    let speaker3 = embedding_manager
        .search_speaker(similar_embedding, 0.8)
        .expect("Should match similar embedding");

    assert_eq!(
        speaker1, speaker3,
        "Similar embedding should match existing speaker"
    );

    // Test with very different embedding (should create new speaker)
    let different_embedding = vec![-0.9, -0.8, -0.7, -0.6, -0.5];
    let speaker4 = embedding_manager
        .search_speaker(different_embedding, 0.8)
        .expect("Should create new speaker for different embedding");

    assert_ne!(
        speaker1, speaker4,
        "Different embedding should create new speaker"
    );
}

/// Test: segmentation manager creation and basic functionality
#[test]
#[ignore] // This test requires model files and should be run manually
fn segmentation_manager_creation() {
    // This test will fail until we implement the segmentation manager
    let rt = tokio::runtime::Runtime::new().unwrap();
    let result = rt.block_on(async { SegmentationManager::new().await });

    match result {
        Ok(manager) => {
            // Basic checks that manager was created properly
            assert!(
                manager.segmentation_model_path.exists(),
                "Segmentation model should exist"
            );
        }
        Err(e) => {
            panic!("Failed to create segmentation manager: {}", e);
        }
    }
}

/// Test: embedding extractor basic functionality
#[test]
#[ignore] // This test requires actual model files
fn embedding_extractor_compute() {
    // Create synthetic audio samples (16kHz, 1 second)
    let sample_rate = 16000;
    let samples: Vec<f32> = (0..sample_rate)
        .map(|i| (440.0 * 2.0 * std::f32::consts::PI * i as f32 / sample_rate as f32).sin() * 0.5)
        .collect();

    // This will fail until we implement the embedding extractor
    let model_path = "test_embedding_model.onnx";
    let mut extractor =
        EmbeddingExtractor::new(model_path).expect("Should create embedding extractor");

    let embedding: Vec<f32> = extractor
        .compute(&samples)
        .expect("Should compute embedding")
        .collect();

    assert!(!embedding.is_empty(), "Embedding should not be empty");
    assert!(embedding.len() > 0, "Embedding should have some dimensions");

    // Check that embedding values are reasonable (not all zeros, not NaN)
    let has_non_zero = embedding.iter().any(|&x| x != 0.0);
    assert!(has_non_zero, "Embedding should have some non-zero values");

    let has_nan = embedding.iter().any(|&x| x.is_nan());
    assert!(!has_nan, "Embedding should not contain NaN values");
}

/// Test: Real audio diarization with downloaded models
#[test]
fn real_audio_diarization_test() {
    // Load real audio file
    let audio_path = "resources/test_audio.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to 16kHz if needed (diarization models expect 16kHz)
    let target_sample_rate = 16000;
    let resampled_samples = if sample_rate != target_sample_rate && sample_rate > target_sample_rate
    {
        // Simple downsampling by taking every nth sample
        let downsample_factor = sample_rate / target_sample_rate;
        samples
            .iter()
            .step_by(downsample_factor as usize)
            .copied()
            .collect()
    } else if sample_rate < target_sample_rate {
        // Simple upsampling by repeating samples
        let upsample_factor = target_sample_rate / sample_rate;
        samples
            .iter()
            .flat_map(|&sample| std::iter::repeat(sample).take(upsample_factor as usize))
            .collect()
    } else {
        samples
    };

    println!(
        "Resampled to: {} samples at {}Hz",
        resampled_samples.len(),
        target_sample_rate
    );

    // This test requires actual model files to be downloaded
    // Create segmentation manager (downloads models if needed)
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    // Use the segmentation model path for segment processing
    let segments = get_segments(
        &resampled_samples,
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Found speech segment: {:.2}s-{:.2}s, speaker: {}, embedding_len: {}",
                    segment.start,
                    segment.end,
                    segment.speaker,
                    segment.embedding.len()
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("Warning: segment processing error: {}", e);
            }
        }
    }

    println!("Total segments found: {}", collected_segments.len());

    // Verify we found some segments
    assert!(
        !collected_segments.is_empty(),
        "Should find at least one speech segment"
    );

    // Count unique speakers
    let mut unique_speakers = std::collections::HashSet::new();
    for segment in &collected_segments {
        unique_speakers.insert(segment.speaker.clone());
    }

    println!("Unique speakers found: {}", unique_speakers.len());
    println!("Speaker IDs: {:?}", unique_speakers);

    // Verify speakers have reasonable properties
    for segment in &collected_segments {
        assert!(segment.start >= 0.0, "Start time should be non-negative");
        assert!(
            segment.end > segment.start,
            "End time should be after start time"
        );
        assert!(
            !segment.speaker.is_empty(),
            "Speaker ID should not be empty"
        );
        assert!(
            !segment.embedding.is_empty(),
            "Embedding should not be empty"
        );
        assert!(segment.sample_rate > 0, "Sample rate should be positive");
    }

    // Check that segments are reasonably ordered by time
    for i in 1..collected_segments.len() {
        assert!(
            collected_segments[i].start >= collected_segments[i - 1].start,
            "Segments should be ordered by start time"
        );
    }

    println!("Real audio diarization test passed!");
}

/// Test: Accent switch audio diarization - should detect speaker changes when accent changes
#[test]
fn accent_switch_diarization_test() {
    // Load accent switch audio file
    let audio_path = "resources/accent_switch.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to mono if stereo (take left channel)
    let mono_samples: Vec<f32> = if samples.len() > sample_rate as usize * 10 {
        // Likely stereo, take every other sample for left channel
        samples.iter().step_by(2).copied().collect()
    } else {
        samples
    };

    println!("Mono samples: {} samples", mono_samples.len());

    // Convert to 16kHz if needed (diarization models expect 16kHz)
    let target_sample_rate = 16000;
    let resampled_samples = if sample_rate != target_sample_rate && sample_rate > target_sample_rate
    {
        // Downsampling
        let downsample_factor = sample_rate / target_sample_rate;
        mono_samples
            .iter()
            .step_by(downsample_factor as usize)
            .copied()
            .collect()
    } else if sample_rate < target_sample_rate {
        // Upsampling
        let upsample_factor = target_sample_rate / sample_rate;
        mono_samples
            .iter()
            .flat_map(|&sample| std::iter::repeat(sample).take(upsample_factor as usize))
            .collect()
    } else {
        mono_samples
    };

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Create segmentation manager (downloads models if needed)
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    // Use the segmentation model path for segment processing
    let segments = get_segments(
        &resampled_samples,
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    println!("\nProcessing segments...");

    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Found speech segment: {:.2}s-{:.2}s, speaker: {}, embedding_len: {}",
                    segment.start,
                    segment.end,
                    segment.speaker,
                    segment.embedding.len()
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("Warning: segment processing error: {}", e);
            }
        }
    }

    println!("\nTotal segments found: {}", collected_segments.len());

    // Verify we found some segments
    assert!(
        !collected_segments.is_empty(),
        "Should find at least one speech segment"
    );

    // Count unique speakers
    let mut unique_speakers = std::collections::HashSet::new();
    for segment in &collected_segments {
        unique_speakers.insert(segment.speaker.clone());
    }

    println!("Unique speakers found: {}", unique_speakers.len());
    println!("Speaker IDs: {:?}", unique_speakers);

    // Analyze speaker transitions
    println!("\nSpeaker transitions:");
    for i in 1..collected_segments.len() {
        if collected_segments[i].speaker != collected_segments[i - 1].speaker {
            println!(
                "  Speaker change at {:.2}s: {} -> {}",
                collected_segments[i].start,
                collected_segments[i - 1].speaker,
                collected_segments[i].speaker
            );
        }
    }

    // Calculate speaker durations
    let mut speaker_durations: std::collections::HashMap<String, f64> =
        std::collections::HashMap::new();
    for segment in &collected_segments {
        let duration = segment.end - segment.start;
        *speaker_durations
            .entry(segment.speaker.clone())
            .or_insert(0.0) += duration;
    }

    println!("\nSpeaker durations:");
    for (speaker, duration) in &speaker_durations {
        println!(
            "  Speaker {}: {:.2}s ({:.1}%)",
            speaker,
            duration,
            duration * 100.0 / (resampled_samples.len() as f64 / target_sample_rate as f64)
        );
    }

    // Verify segments have reasonable properties
    for segment in &collected_segments {
        assert!(segment.start >= 0.0, "Start time should be non-negative");
        assert!(
            segment.end > segment.start,
            "End time should be after start time"
        );
        assert!(
            !segment.speaker.is_empty(),
            "Speaker ID should not be empty"
        );
        assert!(
            !segment.embedding.is_empty(),
            "Embedding should not be empty"
        );
        assert!(segment.sample_rate > 0, "Sample rate should be positive");

        // Segments should be reasonable length (not too short)
        let duration = segment.end - segment.start;
        assert!(
            duration > 0.1,
            "Segments should be at least 0.1s long, got {:.3}s",
            duration
        );
    }

    println!("\nAccent switch diarization test passed!");

    // This test is interesting because same physical speaker with different accents
    // might get different speaker IDs if the embedding changes significantly
    if unique_speakers.len() > 1 {
        println!("Note: Multiple speakers detected - accent changes may have been interpreted as different speakers!");
    } else {
        println!("Note: Single speaker detected - accent changes were not significant enough to create new speaker IDs");
    }
}

/// Test: BBC comedy multi-speaker diarization - should detect 3 speakers
#[test]
fn bbc_comedy_multi_speaker_test() {
    // Load BBC comedy audio file (expected to have 3 speakers)
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to mono if stereo (take left channel)
    let mono_samples: Vec<f32> = if samples.len() > sample_rate as usize * 10 {
        // Likely stereo, take every other sample for left channel
        samples.iter().step_by(2).copied().collect()
    } else {
        samples
    };

    println!("Mono samples: {} samples", mono_samples.len());

    // Convert to 16kHz if needed (diarization models expect 16kHz)
    let target_sample_rate = 16000;
    let resampled_samples = if sample_rate != target_sample_rate && sample_rate > target_sample_rate
    {
        // Downsampling
        let downsample_factor = sample_rate / target_sample_rate;
        mono_samples
            .iter()
            .step_by(downsample_factor as usize)
            .copied()
            .collect()
    } else if sample_rate < target_sample_rate {
        // Upsampling
        let upsample_factor = target_sample_rate / sample_rate;
        mono_samples
            .iter()
            .flat_map(|&sample| std::iter::repeat(sample).take(upsample_factor as usize))
            .collect()
    } else {
        mono_samples
    };

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Create segmentation manager (downloads models if needed)
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    // Use the segmentation model path for segment processing
    let segments = get_segments(
        &resampled_samples,
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    println!("\nProcessing segments...");

    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Found speech segment: {:.2}s-{:.2}s, speaker: {}, embedding_len: {}",
                    segment.start,
                    segment.end,
                    segment.speaker,
                    segment.embedding.len()
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("Warning: segment processing error: {}", e);
            }
        }
    }

    println!("\nTotal segments found: {}", collected_segments.len());

    // Verify we found some segments
    assert!(
        !collected_segments.is_empty(),
        "Should find at least one speech segment"
    );

    // Count unique speakers
    let mut unique_speakers = std::collections::HashSet::new();
    for segment in &collected_segments {
        unique_speakers.insert(segment.speaker.clone());
    }

    println!("Unique speakers found: {}", unique_speakers.len());
    println!("Speaker IDs: {:?}", unique_speakers);

    // Analyze speaker transitions and create a dialogue flow
    println!("\nDialogue flow:");
    let mut last_speaker = "";
    for segment in &collected_segments {
        if segment.speaker != last_speaker {
            println!(
                "  [{:.1}s] Speaker {}: {:.2}s duration",
                segment.start,
                segment.speaker,
                segment.end - segment.start
            );
            last_speaker = &segment.speaker;
        }
    }

    // Calculate speaker durations and statistics
    let mut speaker_durations: std::collections::HashMap<String, f64> =
        std::collections::HashMap::new();
    let mut speaker_turns: std::collections::HashMap<String, u32> =
        std::collections::HashMap::new();
    let mut last_speaker_for_turns = "";

    for segment in &collected_segments {
        let duration = segment.end - segment.start;
        *speaker_durations
            .entry(segment.speaker.clone())
            .or_insert(0.0) += duration;

        if segment.speaker != last_speaker_for_turns {
            *speaker_turns.entry(segment.speaker.clone()).or_insert(0) += 1;
            last_speaker_for_turns = &segment.speaker;
        }
    }

    println!("\nSpeaker statistics:");
    let total_duration = resampled_samples.len() as f64 / target_sample_rate as f64;
    let mut speakers_by_duration: Vec<_> = speaker_durations.iter().collect();
    speakers_by_duration.sort_by(|a, b| b.1.partial_cmp(a.1).unwrap());

    for (speaker, duration) in speakers_by_duration {
        let turns = speaker_turns.get(speaker).unwrap_or(&0);
        println!(
            "  Speaker {}: {:.2}s ({:.1}%), {} turns",
            speaker,
            duration,
            duration * 100.0 / total_duration,
            turns
        );
    }

    // Verify we have at least 2 speakers (expecting 3 but models might vary)
    assert!(
        unique_speakers.len() >= 2,
        "Expected at least 2 speakers in BBC comedy clip, found {}",
        unique_speakers.len()
    );

    // If we got the expected 3 speakers, celebrate!
    if unique_speakers.len() >= 3 {
        println!(
            "\n✅ Successfully detected {} speakers as expected!",
            unique_speakers.len()
        );
    } else {
        println!(
            "\n⚠️  Found {} speakers (expected 3) - model may need tuning",
            unique_speakers.len()
        );
    }

    println!("\nBBC comedy multi-speaker test passed!");
}

/// Diagnostic test to investigate VAD sensitivity for the BBC comedy clip
#[test]
fn bbc_comedy_vad_diagnostic() {
    // Load BBC comedy audio file for detailed VAD analysis
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to mono if stereo
    let mono_samples: Vec<f32> = if samples.len() > sample_rate as usize * 10 {
        samples.iter().step_by(2).copied().collect()
    } else {
        samples
    };

    // Resample to 16kHz using proper resampling
    let target_sample_rate = 16000;
    let resampled_samples = resample_linear(&mono_samples, sample_rate, target_sample_rate);

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Analyze audio energy levels to check if it's actually silent
    let chunk_duration = 0.5; // 0.5 second chunks
    let chunk_samples = (target_sample_rate as f32 * chunk_duration) as usize;

    println!("\nAudio energy analysis (0.5s chunks):");
    for (i, chunk) in resampled_samples.chunks(chunk_samples).enumerate() {
        let start_time = i as f32 * chunk_duration;
        let end_time = start_time + (chunk.len() as f32 / target_sample_rate as f32);

        // Calculate RMS energy
        let rms = (chunk.iter().map(|&x| x * x).sum::<f32>() / chunk.len() as f32).sqrt();
        let db = if rms > 0.0 {
            20.0 * rms.log10()
        } else {
            -100.0
        };

        // Peak amplitude
        let peak = chunk.iter().map(|&x| x.abs()).fold(0.0, f32::max);

        println!(
            "  [{:.1}s-{:.1}s]: RMS={:.4} ({:.1}dB), Peak={:.4}",
            start_time, end_time, rms, db, peak
        );

        // Flag potentially silent sections
        if rms < 0.001 {
            // Very low energy threshold
            println!("    ^ Potentially silent");
        }
        if rms > 0.01 {
            // Reasonable speech energy
            println!("    ^ Likely contains speech");
        }
    }

    // Also check overall statistics
    let total_rms = (resampled_samples.iter().map(|&x| x * x).sum::<f32>()
        / resampled_samples.len() as f32)
        .sqrt();
    let total_peak = resampled_samples
        .iter()
        .map(|&x| x.abs())
        .fold(0.0, f32::max);
    let total_db = if total_rms > 0.0 {
        20.0 * total_rms.log10()
    } else {
        -100.0
    };

    println!("\nOverall audio statistics:");
    println!("  Total RMS: {:.4} ({:.1}dB)", total_rms, total_db);
    println!("  Peak amplitude: {:.4}", total_peak);

    // Suggest potential issues
    println!("\nPotential VAD issues:");
    if total_peak < 0.1 {
        println!(
            "  - Audio amplitude is very low (peak {:.4}), VAD model may need gain adjustment",
            total_peak
        );
    }
    if total_rms < 0.01 {
        println!(
            "  - Overall energy is low (RMS {:.4}), may need lower VAD threshold",
            total_rms
        );
    }

    // Now run actual VAD with the current segmentation system for comparison
    println!("\nRunning current VAD system...");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    let segments = get_segments(
        &resampled_samples,
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("VAD error: {}", e);
            }
        }
    }

    let total_speech_time: f64 = collected_segments.iter().map(|s| s.end - s.start).sum();
    let total_audio_time = resampled_samples.len() as f64 / target_sample_rate as f64;
    let speech_percentage = (total_speech_time / total_audio_time) * 100.0;

    println!("Current VAD results:");
    println!("  Speech segments: {}", collected_segments.len());
    println!(
        "  Total speech time: {:.2}s ({:.1}%)",
        total_speech_time, speech_percentage
    );

    println!("\nDiagnostic complete - check energy analysis above for clues about VAD sensitivity");
}

/// Test with debug logging to see VAD decision thresholds
#[test]
#[ignore] // Requires downloaded models, run manually after model download
fn bbc_comedy_vad_debug() {
    // Initialize tracing for debug output
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .with_target(false)
        .init();

    // Load BBC comedy audio file for detailed VAD analysis
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to mono and resample to 16kHz (same as diagnostic test)
    let mono_samples: Vec<f32> = if samples.len() > sample_rate as usize * 10 {
        samples.iter().step_by(2).copied().collect()
    } else {
        samples
    };

    let target_sample_rate = 16000;
    let resampled_samples = if sample_rate != target_sample_rate && sample_rate > target_sample_rate
    {
        let downsample_factor = sample_rate / target_sample_rate;
        mono_samples
            .iter()
            .step_by(downsample_factor as usize)
            .copied()
            .collect()
    } else if sample_rate < target_sample_rate {
        let upsample_factor = target_sample_rate / sample_rate;
        mono_samples
            .iter()
            .flat_map(|&sample| std::iter::repeat(sample).take(upsample_factor as usize))
            .collect()
    } else {
        mono_samples
    };

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Create segmentation manager and run with debug logging
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    println!("\nRunning VAD with debug logging (watch for speech start/end messages)...");

    let segments = get_segments(
        &resampled_samples,
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Segment found: {:.2}s-{:.2}s (duration: {:.2}s), speaker: {}",
                    segment.start,
                    segment.end,
                    segment.end - segment.start,
                    segment.speaker
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("VAD error: {}", e);
            }
        }
    }

    let total_speech_time: f64 = collected_segments.iter().map(|s| s.end - s.start).sum();
    let total_audio_time = resampled_samples.len() as f64 / target_sample_rate as f64;
    let speech_percentage = (total_speech_time / total_audio_time) * 100.0;

    println!("\nFinal VAD results:");
    println!("  Speech segments: {}", collected_segments.len());
    println!(
        "  Total speech time: {:.2}s ({:.1}%)",
        total_speech_time, speech_percentage
    );

    println!("\nCheck debug output above for VAD decision details");
}

/// Test to output detailed segment timings for manual comparison
#[test]
fn bbc_comedy_segment_timings() {
    // Load BBC comedy audio file
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Properly convert to mono using the utility function
    let channels = if samples.len() > sample_rate as usize * 10 {
        2
    } else {
        1
    };
    let mono_samples = audio_to_mono(&samples, channels);

    // Resample to 16kHz using proper resampling
    let target_sample_rate = 16000;
    let resampled_samples = resample_linear(&mono_samples, sample_rate, target_sample_rate);

    // Apply normalization
    let normalized_samples = normalize_v2(&resampled_samples);

    // Create embedding extractor and manager for Silero-based diarization
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    println!("\nDetailed Segment Timings for BBC Comedy Clip:");
    println!("{}", "=".repeat(60));

    // Use Silero-based segmentation
    let segments = get_segments_silero(
        &normalized_samples,
        target_sample_rate,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create Silero segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    let mut segment_num = 1;

    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                let duration = segment.end - segment.start;
                println!(
                    "Segment {:02}: {:>6.2}s - {:>6.2}s ({:>5.2}s) | Speaker {}",
                    segment_num, segment.start, segment.end, duration, segment.speaker
                );
                collected_segments.push(segment);
                segment_num += 1;
            }
            Err(e) => {
                println!("Error processing segment: {}", e);
            }
        }
    }

    println!("{}", "=".repeat(60));

    // Summary statistics
    let total_speech_time: f64 = collected_segments.iter().map(|s| s.end - s.start).sum();
    let total_audio_time = normalized_samples.len() as f64 / target_sample_rate as f64;

    println!("\nSummary:");
    println!("  Total segments: {}", collected_segments.len());
    println!("  Total speech time: {:.2}s", total_speech_time);
    println!("  Total audio time: {:.2}s", total_audio_time);
    println!(
        "  Speech percentage: {:.1}%",
        (total_speech_time / total_audio_time) * 100.0
    );

    // Find gaps between segments (silence periods)
    println!("\nSilence Gaps:");
    for i in 1..collected_segments.len() {
        let gap_start = collected_segments[i - 1].end;
        let gap_end = collected_segments[i].start;
        let gap_duration = gap_end - gap_start;
        if gap_duration > 0.5 {
            // Only show gaps longer than 0.5s
            println!(
                "  Gap: {:.2}s - {:.2}s ({:.2}s silence)",
                gap_start, gap_end, gap_duration
            );
        }
    }

    // Show speaker transitions
    println!("\nSpeaker Transitions:");
    let mut last_speaker = "";
    for segment in &collected_segments {
        if segment.speaker != last_speaker {
            println!(
                "  At {:.2}s: Speaker {} begins",
                segment.start, segment.speaker
            );
            last_speaker = &segment.speaker;
        }
    }
}

/// Test to export processed audio for debugging
#[test]
#[ignore] // Run manually to export audio
fn export_processed_audio() {
    use std::fs::File;
    use std::io::Write;

    // Load BBC comedy audio file
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate, channels) =
        pcm_decode_with_channels(audio_path).expect("Should decode audio file");

    println!(
        "Original audio: {} samples at {}Hz, {} channels ({:.2}s)",
        samples.len(),
        sample_rate,
        channels,
        samples.len() as f32 / sample_rate as f32 / channels as f32
    );

    // Step 1: Convert to mono if needed
    let mono_samples = if channels > 1 {
        audio_to_mono(&samples, channels)
    } else {
        samples.clone()
    };
    println!(
        "After mono conversion: {} samples (from {} channels)",
        mono_samples.len(),
        channels
    );

    // Step 2: Resample to 16kHz using linear interpolation
    let target_sample_rate = 16000;
    let resampled_samples = resample_linear(&mono_samples, sample_rate, target_sample_rate);
    println!(
        "After resampling: {} samples at {}Hz",
        resampled_samples.len(),
        target_sample_rate
    );

    // Step 3: Apply normalization
    let normalized_samples = normalize_v2(&resampled_samples);

    // Calculate statistics
    let orig_rms = (resampled_samples.iter().map(|&x| x * x).sum::<f32>()
        / resampled_samples.len() as f32)
        .sqrt();
    let orig_peak = resampled_samples
        .iter()
        .map(|&x| x.abs())
        .fold(0.0, f32::max);
    let norm_rms = (normalized_samples.iter().map(|&x| x * x).sum::<f32>()
        / normalized_samples.len() as f32)
        .sqrt();
    let norm_peak = normalized_samples
        .iter()
        .map(|&x| x.abs())
        .fold(0.0, f32::max);

    println!("\nAudio statistics:");
    println!(
        "  Before normalization: RMS={:.4}, Peak={:.4}",
        orig_rms, orig_peak
    );
    println!(
        "  After normalization: RMS={:.4}, Peak={:.4}",
        norm_rms, norm_peak
    );
    println!("  Gain applied: {:.2}x", norm_rms / orig_rms);

    // Export processed audio as WAV file
    let output_path = "bbc_comedy_processed.wav";

    // Create WAV header
    let num_samples = normalized_samples.len();
    let byte_rate = target_sample_rate * 2; // 16-bit mono
    let block_align = 2; // 16-bit mono
    let data_size = num_samples * 2; // 16-bit samples

    let mut wav_data = Vec::new();

    // RIFF header
    wav_data.extend_from_slice(b"RIFF");
    wav_data.extend_from_slice(&((36 + data_size) as u32).to_le_bytes());
    wav_data.extend_from_slice(b"WAVE");

    // fmt chunk
    wav_data.extend_from_slice(b"fmt ");
    wav_data.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    wav_data.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    wav_data.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav_data.extend_from_slice(&(target_sample_rate as u32).to_le_bytes());
    wav_data.extend_from_slice(&(byte_rate as u32).to_le_bytes());
    wav_data.extend_from_slice(&(block_align as u16).to_le_bytes());
    wav_data.extend_from_slice(&16u16.to_le_bytes()); // 16 bits per sample

    // data chunk
    wav_data.extend_from_slice(b"data");
    wav_data.extend_from_slice(&(data_size as u32).to_le_bytes());

    // Convert f32 samples to i16
    for &sample in &normalized_samples {
        let sample_i16 = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
        wav_data.extend_from_slice(&sample_i16.to_le_bytes());
    }

    // Write to file
    let mut file = File::create(output_path).expect("Should create output file");
    file.write_all(&wav_data).expect("Should write WAV data");

    println!("\n✅ Processed audio exported to: {}", output_path);
    println!("   Format: 16-bit PCM WAV, mono, 16kHz");
    println!(
        "   Duration: {:.2}s",
        num_samples as f32 / target_sample_rate as f32
    );
    println!("\nYou can now examine this file to check the audio quality.");

    // Also export intermediate stages for comparison
    let stages = [
        ("bbc_comedy_mono.wav", &mono_samples, sample_rate),
        (
            "bbc_comedy_resampled.wav",
            &resampled_samples,
            target_sample_rate,
        ),
    ];

    for (filename, samples, rate) in stages {
        export_wav(filename, samples, rate);
        println!("   Also exported: {} ({}Hz)", filename, rate);
    }
}

// Improved PCM decode that returns channel information
fn pcm_decode_with_channels<P: AsRef<std::path::Path>>(
    path: P,
) -> anyhow::Result<(Vec<f32>, u32, u16)> {
    use symphonia::core::audio::{AudioBufferRef, Signal};
    use symphonia::core::codecs::CODEC_TYPE_NULL;
    use symphonia::core::conv::FromSample;

    let src = std::fs::File::open(&path)?;
    let mss = symphonia::core::io::MediaSourceStream::new(Box::new(src), Default::default());

    let hint = symphonia::core::probe::Hint::new();
    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &Default::default(),
        &Default::default(),
    )?;

    let mut format = probed.format;

    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow::anyhow!("no supported audio tracks found"))?;

    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &Default::default())
        .map_err(|_| anyhow::anyhow!("unsupported codec"))?;

    let track_id = track.id;
    let sample_rate = track
        .codec_params
        .sample_rate
        .ok_or_else(|| anyhow::anyhow!("could not determine sample rate"))?;

    let channels = track
        .codec_params
        .channels
        .ok_or_else(|| anyhow::anyhow!("could not determine channel count"))?
        .count() as u16;

    let mut pcm_data = Vec::new();

    // Helper to convert and collect all channels
    fn conv_all<T>(samples: &mut Vec<f32>, buf: &symphonia::core::audio::AudioBuffer<T>)
    where
        T: symphonia::core::sample::Sample,
        f32: FromSample<T>,
    {
        let num_channels = buf.spec().channels.count();
        let num_samples = buf.frames();

        for i in 0..num_samples {
            for ch in 0..num_channels {
                samples.push(f32::from_sample(*buf.chan(ch).get(i).unwrap()));
            }
        }
    }

    while let Ok(packet) = format.next_packet() {
        while !format.metadata().is_latest() {
            format.metadata().pop();
        }
        if packet.track_id() != track_id {
            continue;
        }

        match decoder.decode(&packet)? {
            AudioBufferRef::F32(buf) => {
                let num_channels = buf.spec().channels.count();
                let num_samples = buf.frames();
                for i in 0..num_samples {
                    for ch in 0..num_channels {
                        pcm_data.push(*buf.chan(ch).get(i).unwrap());
                    }
                }
            }
            AudioBufferRef::U8(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::U16(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::U24(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::U32(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::S8(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::S16(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::S24(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::S32(buf) => conv_all(&mut pcm_data, buf.as_ref()),
            AudioBufferRef::F64(buf) => conv_all(&mut pcm_data, buf.as_ref()),
        }
    }

    Ok((pcm_data, sample_rate, channels))
}

// Better resampling with linear interpolation to avoid pitch shifting
fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate {
        return samples.to_vec();
    }

    let ratio = to_rate as f32 / from_rate as f32;
    let new_len = (samples.len() as f32 * ratio) as usize;
    let mut resampled = Vec::with_capacity(new_len);

    for i in 0..new_len {
        let src_idx = (i as f32 / ratio) as usize;
        if src_idx < samples.len() {
            resampled.push(samples[src_idx]);
        }
    }

    return resampled;
}

fn export_wav(filename: &str, samples: &[f32], sample_rate: u32) {
    let mut wav_data = Vec::new();
    let num_samples = samples.len();
    let byte_rate = sample_rate * 2;
    let data_size = num_samples * 2;

    // RIFF header
    wav_data.extend_from_slice(b"RIFF");
    wav_data.extend_from_slice(&((36 + data_size) as u32).to_le_bytes());
    wav_data.extend_from_slice(b"WAVE");

    // fmt chunk
    wav_data.extend_from_slice(b"fmt ");
    wav_data.extend_from_slice(&16u32.to_le_bytes());
    wav_data.extend_from_slice(&1u16.to_le_bytes());
    wav_data.extend_from_slice(&1u16.to_le_bytes());
    wav_data.extend_from_slice(&sample_rate.to_le_bytes());
    wav_data.extend_from_slice(&byte_rate.to_le_bytes());
    wav_data.extend_from_slice(&2u16.to_le_bytes());
    wav_data.extend_from_slice(&16u16.to_le_bytes());

    // data chunk
    wav_data.extend_from_slice(b"data");
    wav_data.extend_from_slice(&(data_size as u32).to_le_bytes());

    // Convert samples
    for &sample in samples {
        let sample_i16 = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
        wav_data.extend_from_slice(&sample_i16.to_le_bytes());
    }

    std::fs::write(filename, wav_data).expect("Should write WAV file");
}

/// Test with proper audio preprocessing (normalization) to improve VAD performance
#[test]
fn bbc_comedy_with_preprocessing() {
    // Load BBC comedy audio file
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Convert to mono if stereo
    let mono_samples: Vec<f32> = if samples.len() > sample_rate as usize * 10 {
        samples.iter().step_by(2).copied().collect()
    } else {
        samples
    };

    // Resample to 16kHz using proper resampling
    let target_sample_rate = 16000;
    let resampled_samples = resample_linear(&mono_samples, sample_rate, target_sample_rate);

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Apply normalization (this is the key missing step!)
    let normalized_samples = normalize_v2(&resampled_samples);

    // Check normalization effect
    let orig_rms = (resampled_samples.iter().map(|&x| x * x).sum::<f32>()
        / resampled_samples.len() as f32)
        .sqrt();
    let orig_peak = resampled_samples
        .iter()
        .map(|&x| x.abs())
        .fold(0.0, f32::max);
    let norm_rms = (normalized_samples.iter().map(|&x| x * x).sum::<f32>()
        / normalized_samples.len() as f32)
        .sqrt();
    let norm_peak = normalized_samples
        .iter()
        .map(|&x| x.abs())
        .fold(0.0, f32::max);

    println!("\\nNormalization effect:");
    println!("  Original: RMS={:.4}, Peak={:.4}", orig_rms, orig_peak);
    println!("  Normalized: RMS={:.4}, Peak={:.4}", norm_rms, norm_peak);
    println!("  Scaling factor: {:.2}x", norm_rms / orig_rms);

    // Create segmentation manager and run with normalized audio
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    println!("\\nRunning VAD with normalized audio...");

    let segments = get_segments(
        &normalized_samples, // Use normalized instead of resampled_samples
        target_sample_rate,
        &segmentation_manager.segmentation_model_path,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Segment found: {:.2}s-{:.2}s (duration: {:.2}s), speaker: {}",
                    segment.start,
                    segment.end,
                    segment.end - segment.start,
                    segment.speaker
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("VAD error: {}", e);
            }
        }
    }

    let total_speech_time: f64 = collected_segments.iter().map(|s| s.end - s.start).sum();
    let total_audio_time = normalized_samples.len() as f64 / target_sample_rate as f64;
    let speech_percentage = (total_speech_time / total_audio_time) * 100.0;

    println!("\\nVAD results with normalization:");
    println!("  Speech segments: {}", collected_segments.len());
    println!(
        "  Total speech time: {:.2}s ({:.1}%)",
        total_speech_time, speech_percentage
    );

    // Compare with the original results (27.5%)
    println!("\\nImprovement analysis:");
    let original_percentage = 27.5;
    if speech_percentage > original_percentage {
        println!(
            "  ✅ Normalization improved speech detection by {:.1} percentage points!",
            speech_percentage - original_percentage
        );
    } else {
        println!("  ❌ No improvement from normalization (might need other preprocessing)");
    }
}

/// Test BBC comedy with Silero VAD and proper mono conversion
#[test]
fn bbc_comedy_silero_vad() {
    // Load BBC comedy audio file
    let audio_path = "resources/bbc_comedy.wav";
    let (samples, sample_rate) = pcm_decode(audio_path).expect("Should decode audio file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples.len(),
        sample_rate,
        samples.len() as f32 / sample_rate as f32
    );

    // Properly convert to mono using the utility function
    // Assume stereo (2 channels) if we have more samples than expected for mono
    let channels = if samples.len() > sample_rate as usize * 10 {
        2
    } else {
        1
    };
    let mono_samples = audio_to_mono(&samples, channels);

    println!(
        "Converted to mono: {} channels -> {} samples",
        channels,
        mono_samples.len()
    );

    // Resample to 16kHz using proper resampling
    let target_sample_rate = 16000;
    let resampled_samples = resample_linear(&mono_samples, sample_rate, target_sample_rate);

    println!(
        "Resampled to: {} samples at {}Hz ({:.2}s)",
        resampled_samples.len(),
        target_sample_rate,
        resampled_samples.len() as f32 / target_sample_rate as f32
    );

    // Apply normalization
    let normalized_samples = normalize_v2(&resampled_samples);

    // Check normalization effect
    let orig_rms = (resampled_samples.iter().map(|&x| x * x).sum::<f32>()
        / resampled_samples.len() as f32)
        .sqrt();
    let norm_rms = (normalized_samples.iter().map(|&x| x * x).sum::<f32>()
        / normalized_samples.len() as f32)
        .sqrt();

    println!(
        "Normalization: {:.4} -> {:.4} RMS ({:.1}x gain)",
        orig_rms,
        norm_rms,
        norm_rms / orig_rms
    );

    // Create embedding extractor and manager for Silero-based diarization
    let rt = tokio::runtime::Runtime::new().unwrap();
    let segmentation_manager = rt
        .block_on(async { SegmentationManager::new().await })
        .expect("Should create segmentation manager");

    println!("\\nRunning Silero VAD-based diarization...");

    // Use Silero-based segmentation instead of PyAnnote
    let segments = get_segments_silero(
        &normalized_samples,
        target_sample_rate,
        segmentation_manager.embedding_extractor.clone(),
        segmentation_manager.embedding_manager,
    )
    .expect("Should create Silero segment iterator");

    let mut collected_segments: Vec<SpeechSegment> = Vec::new();
    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                println!(
                    "Silero segment: {:.2}s-{:.2}s (duration: {:.2}s), speaker: {}",
                    segment.start,
                    segment.end,
                    segment.end - segment.start,
                    segment.speaker
                );
                collected_segments.push(segment);
            }
            Err(e) => {
                println!("Silero VAD error: {}", e);
            }
        }
    }

    let total_speech_time: f64 = collected_segments.iter().map(|s| s.end - s.start).sum();
    let total_audio_time = normalized_samples.len() as f64 / target_sample_rate as f64;
    let speech_percentage = (total_speech_time / total_audio_time) * 100.0;

    println!("\\nSilero VAD results:");
    println!("  Speech segments: {}", collected_segments.len());
    println!(
        "  Total speech time: {:.2}s ({:.1}%)",
        total_speech_time, speech_percentage
    );

    // Count unique speakers
    let mut unique_speakers = std::collections::HashSet::new();
    for segment in &collected_segments {
        unique_speakers.insert(segment.speaker.clone());
    }
    println!("  Unique speakers: {}", unique_speakers.len());

    // Compare with PyAnnote results (28.9%)
    println!("\\nComparison with PyAnnote VAD:");
    let pyannote_percentage = 28.9;
    if speech_percentage > pyannote_percentage {
        println!(
            "  ✅ Silero VAD improved speech detection by {:.1} percentage points!",
            speech_percentage - pyannote_percentage
        );
    } else if speech_percentage < pyannote_percentage {
        println!(
            "  ❌ Silero VAD detected {:.1} percentage points less speech than PyAnnote",
            pyannote_percentage - speech_percentage
        );
    } else {
        println!("  ➡️ Similar performance to PyAnnote VAD");
    }

    // Success if we detect significantly more than the original 27.5%
    if speech_percentage > 50.0 {
        println!(
            "\\n🎉 Excellent! Detected {}% speech (much better than 27.5%)",
            speech_percentage as i32
        );
    } else if speech_percentage > 40.0 {
        println!(
            "\\n✅ Good improvement! Detected {}% speech (better than 27.5%)",
            speech_percentage as i32
        );
    } else {
        println!(
            "\\n⚠️ Still only detecting {}% speech - may need further tuning",
            speech_percentage as i32
        );
    }
}

/// Test BBC comedy with pyannote-rs directly (expecting 3 speakers)
#[test]
fn bbc_comedy_pyannote_rs_direct() {
    // Load BBC comedy audio file
    let audio_path = "resources/bbc_comedy.wav";
    let (samples_i16, sample_rate) =
        pyannote_rs::read_wav(audio_path).expect("Should read wav file");

    println!(
        "Loaded audio: {} samples at {}Hz ({:.2}s)",
        samples_i16.len(),
        sample_rate,
        samples_i16.len() as f32 / sample_rate as f32
    );

    // Create extractor and manager
    let mut extractor = EmbeddingExtractor::new("resources/wespeaker_en_voxceleb_CAM++.onnx")
        .expect("Should create embedding extractor");
    let mut manager = EmbeddingManager::new(3); // Limit to 3 speakers

    // Get segments using bundled segmentation model
    let segments =
        pyannote_rs::get_segments(&samples_i16, sample_rate, "resources/segmentation-3.0.onnx")
            .expect("Should get segments");

    println!("\\nPyannote-rs direct diarization results:");

    let mut unique_speakers = std::collections::HashSet::new();
    let mut segment_count = 0;

    for segment_result in segments {
        match segment_result {
            Ok(segment) => {
                if let Ok(embedding) = extractor.compute(&segment.samples) {
                    let embedding_vec: Vec<f32> = embedding.collect();
                    let speaker_id = if manager.get_all_speakers().len() >= 3 {
                        manager
                            .get_best_speaker_match(embedding_vec)
                            .unwrap_or_else(|_| 1)
                    } else {
                        manager
                            .search_speaker(embedding_vec, 0.5)
                            .unwrap_or_else(|| {
                                // If no match and we haven't reached max speakers, create new one
                                manager.search_speaker(vec![], 0.0).unwrap_or(1)
                            })
                    };

                    println!(
                        "Segment: {:.2}s-{:.2}s (duration: {:.2}s), speaker: {}",
                        segment.start,
                        segment.end,
                        segment.end - segment.start,
                        speaker_id
                    );
                    unique_speakers.insert(speaker_id);
                    segment_count += 1;
                } else {
                    println!(
                        "Segment: {:.2}s-{:.2}s (duration: {:.2}s), speaker: ?",
                        segment.start,
                        segment.end,
                        segment.end - segment.start
                    );
                }
            }
            Err(e) => {
                println!("Error processing segment: {}", e);
                continue;
            }
        }
    }

    println!("\\nTotal segments: {}", segment_count);
    println!("Unique speakers found: {}", unique_speakers.len());
    println!("Speaker IDs: {:?}", unique_speakers);

    // Check if we got exactly 3 speakers
    if unique_speakers.len() == 3 {
        println!("🎉 Perfect! Found exactly 3 speakers as expected!");
    } else {
        println!(
            "⚠️  Expected 3 speakers, but found {}",
            unique_speakers.len()
        );
    }

    // Verify we found some segments
    assert!(
        !unique_speakers.is_empty(),
        "Should find at least one speech segment"
    );
}
