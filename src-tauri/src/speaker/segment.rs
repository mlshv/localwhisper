use anyhow::{Context, Result};
use ndarray::{ArrayBase, Axis, IxDyn, ViewRepr};
use std::{cmp::Ordering, path::Path, sync::Arc, sync::Mutex};
use tracing::error;

use super::{embedding::EmbeddingExtractor, embedding_manager::EmbeddingManager, ort_session::create_ort_session};
use crate::stt::{VadEngine, SileroVad};

#[derive(Debug, Clone)]
#[repr(C)]
pub struct SpeechSegment {
    pub start: f64,
    pub end: f64,
    pub samples: Vec<f32>,
    pub speaker: String,
    pub embedding: Vec<f32>,
    pub sample_rate: u32,
}

fn find_max_index(row: ArrayBase<ViewRepr<&f32>, IxDyn>) -> Result<usize> {
    let (max_index, _) = row
        .iter()
        .enumerate()
        .max_by(|a, b| {
            a.1.partial_cmp(b.1)
                .context("Comparison error")
                .unwrap_or(Ordering::Equal)
        })
        .context("sub_row should not be empty")?;
    Ok(max_index)
}

fn create_speech_segment(
    start_offset: f64,
    offset: i32,
    sample_rate: u32,
    samples: &[f32],
    padded_samples: &[f32],
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    embedding_manager: &mut EmbeddingManager,
) -> Result<SpeechSegment> {
    let start = start_offset / sample_rate as f64;
    let end = offset as f64 / sample_rate as f64;

    let start_f64 = start * (sample_rate as f64);
    let end_f64 = end * (sample_rate as f64);

    let start_idx = start_f64.min((samples.len() - 1600) as f64) as usize;
    let mut end_idx = end_f64.min(samples.len() as f64) as usize;

    // TODO: Why is this empty sometimes?
    let mut samples = padded_samples[start_idx..end_idx].to_vec();
    // // Ensure the segment has at least 1600 samples
    let min_length = 1600;
    let segment_samples = if end_idx - start_idx < min_length {
        if end_idx + (min_length - (end_idx - start_idx)) <= samples.len() {
            // Increase the end index if possible
            end_idx += min_length - (end_idx - start_idx);
            &padded_samples[start_idx..end_idx]
        } else if start_idx >= min_length - (end_idx - start_idx) {
            // Otherwise, pad the samples.

            samples.resize(1600, 0.0);

            samples.as_slice()
        } else {
            &padded_samples[start_idx..end_idx]
        }
    } else {
        &padded_samples[start_idx..end_idx]
    };

    let embedding = match get_speaker_embedding(embedding_extractor, segment_samples) {
        Ok(embedding) => embedding,
        Err(e) => {
            error!("Failed to compute speaker embedding: {}", e);
            vec![0.0; 512]
        }
    };
    let speaker = get_speaker_from_embedding(embedding_manager, embedding.clone());

    Ok(SpeechSegment {
        start,
        end,
        samples: segment_samples.to_vec(),
        speaker,
        embedding,
        sample_rate,
    })
}

fn handle_new_segment(
    current_segment: Option<SpeechSegment>,
    new_segment: SpeechSegment,
    segments: &mut Vec<SpeechSegment>,
) -> Option<SpeechSegment> {
    if let Some(mut prev_segment) = current_segment {
        if prev_segment.speaker == new_segment.speaker {
            // Merge segments
            prev_segment.end = new_segment.end;
            prev_segment.samples.extend(new_segment.samples);
            Some(prev_segment)
        } else {
            // Different speaker, push previous and start new
            segments.push(prev_segment);
            Some(new_segment)
        }
    } else {
        Some(new_segment)
    }
}

pub struct SegmentIterator {
    samples: Vec<f32>,
    sample_rate: u32,
    session: ort::session::Session,
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    embedding_manager: EmbeddingManager,
    current_position: usize,
    frame_size: i32,
    window_size: usize,
    is_speeching: bool,
    offset: i32,
    start_offset: f64,
    current_segment: Option<SpeechSegment>,
    padded_samples: Vec<f32>,
}

impl SegmentIterator {
    pub fn new<P: AsRef<Path>>(
        samples: Vec<f32>,
        sample_rate: u32,
        model_path: P,
        embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
        embedding_manager: EmbeddingManager,
    ) -> Result<Self> {
        let session = create_ort_session(model_path.as_ref())?;
        let window_size = (sample_rate * 10) as usize;

        let padded_samples = {
            let mut padded = samples.clone();
            padded.extend(vec![0.0; window_size - (samples.len() % window_size)]);
            padded
        };

        Ok(Self {
            samples,
            sample_rate,
            session,
            embedding_extractor,
            embedding_manager,
            current_position: 0,
            frame_size: 270,
            window_size,
            is_speeching: false,
            offset: 721, // frame_start
            start_offset: 0.0,
            current_segment: None,
            padded_samples,
        })
    }

    fn process_window(&mut self, window: &[f32]) -> Result<Option<SpeechSegment>> {
        let array = ndarray::Array1::from_vec(window.to_vec());
        let array = array
            .view()
            .insert_axis(Axis(0))
            .insert_axis(Axis(1))
            .to_owned();

        let inputs = ort::inputs![array].context("Failed to prepare inputs")?;
        let ort_outs = self
            .session
            .run(inputs)
            .context("Failed to run the session")?;
        let ort_out = ort_outs.get("output").context("Output tensor not found")?;

        let ort_out = ort_out
            .try_extract_tensor::<f32>()
            .context("Failed to extract tensor")?;

        let mut result = None;

        for row in ort_out.outer_iter() {
            for sub_row in row.axis_iter(Axis(0)) {
                let max_index = find_max_index(sub_row.clone())?;
                
                // Extract confidence scores for debugging
                let no_speech_prob = sub_row.get(0).unwrap_or(&0.0);
                let speech_prob = sub_row.get(1).unwrap_or(&0.0);
                let time_sec = self.offset as f64 / self.sample_rate as f64;
                
                // Debug: Print VAD decisions periodically (every ~1 second)
                if self.offset % (self.sample_rate as i32) < self.frame_size {
                    tracing::debug!("VAD at {:.1}s: no_speech={:.3}, speech={:.3}, decision={}", 
                                  time_sec, no_speech_prob, speech_prob, 
                                  if max_index != 0 { "SPEECH" } else { "SILENCE" });
                }

                if max_index != 0 {
                    if !self.is_speeching {
                        self.start_offset = self.offset as f64;
                        self.is_speeching = true;
                        tracing::info!("Speech started at {:.2}s (speech_prob={:.3})", 
                                     time_sec, speech_prob);
                    }
                } else if self.is_speeching {
                    tracing::info!("Speech ended at {:.2}s (no_speech_prob={:.3})", 
                                 time_sec, no_speech_prob);
                    let new_segment = match create_speech_segment(
                        self.start_offset,
                        self.offset,
                        self.sample_rate,
                        &self.samples,
                        &self.padded_samples,
                        self.embedding_extractor.clone(),
                        &mut self.embedding_manager,
                    ) {
                        Ok(segment) => segment,
                        Err(e) => {
                            return Err(e);
                        }
                    };

                    let mut segments = Vec::new();
                    self.current_segment =
                        handle_new_segment(self.current_segment.take(), new_segment, &mut segments);

                    if !segments.is_empty() {
                        result = segments.pop();
                    }

                    self.is_speeching = false;
                }
                self.offset += self.frame_size;
            }
        }

        Ok(result)
    }
}

impl Iterator for SegmentIterator {
    type Item = Result<SpeechSegment>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut result = None;

        while self.current_position < self.padded_samples.len() - 1 {
            let end = (self.current_position + self.window_size).min(self.padded_samples.len());

            let window = if end == self.padded_samples.len() {
                self.padded_samples[self.current_position..].to_vec()
            } else {
                self.padded_samples[self.current_position..end].to_vec()
            };

            // Process the window
            match self.process_window(&window) {
                Ok(Some(segment)) => {
                    result = Some(Ok(segment));
                }
                Ok(None) => {}
                Err(e) => {
                    result = Some(Err(e));
                    break;
                }
            }

            // Update current_position after processing the window
            self.current_position += self.window_size;
        }

        // If a segment was found, return it
        if let Some(segment) = result {
            return Some(segment);
        }

        // Return final segment if exists
        if let Some(last_segment) = self.current_segment.take() {
            return Some(Ok(last_segment));
        }

        None
    }
}

pub fn get_segments<P: AsRef<Path>>(
    samples: &[f32],
    sample_rate: u32,
    model_path: P,
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    embedding_manager: EmbeddingManager,
) -> Result<SegmentIterator> {
    SegmentIterator::new(
        samples.to_vec(),
        sample_rate,
        model_path,
        embedding_extractor,
        embedding_manager,
    )
}

/// New Silero-based segment iterator for better VAD performance
pub struct SileroSegmentIterator {
    samples: Vec<f32>,
    sample_rate: u32,
    vad: SileroVad,
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    embedding_manager: EmbeddingManager,
    current_position: usize,
    chunk_size: usize, // 100ms chunks for Silero VAD
    is_speeching: bool,
    speech_start: usize,
    current_segment: Option<SpeechSegment>,
}

impl SileroSegmentIterator {
    pub fn new(
        samples: Vec<f32>,
        sample_rate: u32,
        embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
        embedding_manager: EmbeddingManager,
    ) -> Result<Self> {
        let vad = SileroVad::new().context("Failed to create Silero VAD")?;
        let chunk_size = (sample_rate as f32 * 0.1) as usize; // 100ms chunks
        
        Ok(Self {
            samples,
            sample_rate,
            vad,
            embedding_extractor,
            embedding_manager,
            current_position: 0,
            chunk_size,
            is_speeching: false,
            speech_start: 0,
            current_segment: None,
        })
    }
    
    fn process_chunk(&mut self, chunk: &[f32]) -> Result<Option<SpeechSegment>> {
        let is_speech = self.vad.is_voice_segment(chunk)
            .context("Silero VAD processing failed")?;
        
        let current_time = self.current_position as f64 / self.sample_rate as f64;
        
        if is_speech && !self.is_speeching {
            // Speech started
            self.is_speeching = true;
            self.speech_start = self.current_position;
            tracing::info!("Silero: Speech started at {:.2}s", current_time);
        } else if !is_speech && self.is_speeching {
            // Speech ended - create segment
            tracing::info!("Silero: Speech ended at {:.2}s", current_time);
            
            let speech_end = self.current_position;
            let segment_samples = if self.speech_start < self.samples.len() && speech_end <= self.samples.len() {
                self.samples[self.speech_start..speech_end].to_vec()
            } else {
                tracing::warn!("Invalid segment boundaries: start={}, end={}, len={}", 
                             self.speech_start, speech_end, self.samples.len());
                vec![]
            };
            
            if segment_samples.len() >= 1600 { // Minimum segment length for embedding
                let new_segment = self.create_speech_segment(
                    self.speech_start,
                    speech_end,
                    &segment_samples,
                )?;
                
                let result = self.handle_new_segment(new_segment);
                self.is_speeching = false;
                return Ok(result);
            }
            
            self.is_speeching = false;
        }
        
        Ok(None)
    }
    
    fn create_speech_segment(
        &mut self,
        start_sample: usize,
        end_sample: usize,
        samples: &[f32],
    ) -> Result<SpeechSegment> {
        let start = start_sample as f64 / self.sample_rate as f64;
        let end = end_sample as f64 / self.sample_rate as f64;
        
        // Ensure we have at least 1600 samples for embedding (pad if necessary)
        let mut segment_samples = samples.to_vec();
        if segment_samples.len() < 1600 {
            segment_samples.resize(1600, 0.0);
        }
        
        let embedding = match get_speaker_embedding(self.embedding_extractor.clone(), &segment_samples) {
            Ok(embedding) => embedding,
            Err(e) => {
                error!("Failed to compute speaker embedding: {}", e);
                vec![0.0; 512]
            }
        };
        
        let speaker = get_speaker_from_embedding(&mut self.embedding_manager, embedding.clone());
        
        Ok(SpeechSegment {
            start,
            end,
            samples: segment_samples,
            speaker,
            embedding,
            sample_rate: self.sample_rate,
        })
    }
    
    fn handle_new_segment(&mut self, new_segment: SpeechSegment) -> Option<SpeechSegment> {
        if let Some(mut prev_segment) = self.current_segment.take() {
            if prev_segment.speaker == new_segment.speaker {
                // Merge segments from same speaker
                prev_segment.end = new_segment.end;
                prev_segment.samples.extend(new_segment.samples);
                self.current_segment = Some(prev_segment);
                None
            } else {
                // Different speaker - return previous segment and store new one
                self.current_segment = Some(new_segment);
                Some(prev_segment)
            }
        } else {
            self.current_segment = Some(new_segment);
            None
        }
    }
}

impl Iterator for SileroSegmentIterator {
    type Item = Result<SpeechSegment>;
    
    fn next(&mut self) -> Option<Self::Item> {
        while self.current_position + self.chunk_size <= self.samples.len() {
            let chunk = self.samples[self.current_position..self.current_position + self.chunk_size].to_vec();
            
            match self.process_chunk(&chunk) {
                Ok(Some(segment)) => {
                    self.current_position += self.chunk_size;
                    return Some(Ok(segment));
                }
                Ok(None) => {
                    self.current_position += self.chunk_size;
                    continue;
                }
                Err(e) => {
                    return Some(Err(e));
                }
            }
        }
        
        // Handle final segment if we're currently in speech
        if self.is_speeching && self.speech_start < self.samples.len() {
            let segment_samples = self.samples[self.speech_start..].to_vec();
            if segment_samples.len() >= 1600 {
                let samples_len = self.samples.len();
                match self.create_speech_segment(self.speech_start, samples_len, &segment_samples) {
                    Ok(segment) => {
                        self.is_speeching = false;
                        let result = self.handle_new_segment(segment);
                        if result.is_some() {
                            return Some(Ok(result.unwrap()));
                        }
                    }
                    Err(e) => return Some(Err(e)),
                }
            }
        }
        
        // Return any remaining segment
        if let Some(segment) = self.current_segment.take() {
            return Some(Ok(segment));
        }
        
        None
    }
}

pub fn get_segments_silero(
    samples: &[f32],
    sample_rate: u32,
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    embedding_manager: EmbeddingManager,
) -> Result<SileroSegmentIterator> {
    SileroSegmentIterator::new(
        samples.to_vec(),
        sample_rate,
        embedding_extractor,
        embedding_manager,
    )
}

fn get_speaker_embedding(
    embedding_extractor: Arc<Mutex<EmbeddingExtractor>>,
    samples: &[f32],
) -> Result<Vec<f32>> {
    match embedding_extractor.lock().unwrap().compute(samples) {
        Ok(embedding) => Ok(embedding.collect::<Vec<f32>>()),
        Err(e) => Err(e),
    }
}

pub fn get_speaker_from_embedding(
    embedding_manager: &mut EmbeddingManager,
    embedding: Vec<f32>,
) -> String {
    let search_threshold = 0.5;

    embedding_manager
        .search_speaker(embedding.clone(), search_threshold)
        .ok_or_else(|| embedding_manager.search_speaker(embedding, 0.0)) // Ensure always to return speaker
        .map(|r| r.to_string())
        .unwrap_or("?".into())
}

