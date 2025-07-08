use anyhow::{Context, Result};
use ndarray::{ArrayBase, Axis, IxDyn, ViewRepr};
use std::{cmp::Ordering, path::Path};

use super::ort_session::create_ort_session;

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
    padded_samples: &[f32],
) -> Result<SpeechSegment> {
    let start = start_offset / sample_rate as f64;
    let end = offset as f64 / sample_rate as f64;

    let start_f64 = start * (sample_rate as f64);
    let end_f64 = end * (sample_rate as f64);

    let start_idx = start_f64.min((padded_samples.len() - 1) as f64) as usize;
    let end_idx = end_f64.min(padded_samples.len() as f64) as usize;

    let segment_samples = &padded_samples[start_idx..end_idx];

    Ok(SpeechSegment {
        start,
        end,
        samples: segment_samples.to_vec(),
        speaker: "speaker".to_string(),
        embedding: vec![],
        sample_rate,
    })
}

fn handle_new_segment(
    current_segment: Option<SpeechSegment>,
    new_segment: SpeechSegment,
) -> Option<SpeechSegment> {
    if let Some(mut prev_segment) = current_segment {
        // always merge with the previous segment, as there's only one speaker
        prev_segment.end = new_segment.end;
        prev_segment.samples.extend(new_segment.samples);
        Some(prev_segment)
    } else {
        // no previous segment, start a new one
        Some(new_segment)
    }
}

pub struct SegmentIterator {
    samples: Vec<f32>,
    sample_rate: u32,
    session: ort::session::Session,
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
    pub fn new<P: AsRef<Path>>(samples: Vec<f32>, sample_rate: u32, model_path: P) -> Result<Self> {
        let session = create_ort_session(model_path.as_ref())?;
        let window_size = (sample_rate * 10) as usize;

        let padded_samples = {
            let mut padded = samples.clone();
            if samples.len() % window_size != 0 {
                padded.extend(vec![0.0; window_size - (samples.len() % window_size)]);
            }
            padded
        };

        Ok(Self {
            samples,
            sample_rate,
            session,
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

    fn process_window(&mut self, window: &[f32]) -> Result<()> {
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

        for row in ort_out.outer_iter() {
            for sub_row in row.axis_iter(Axis(0)) {
                let max_index = find_max_index(sub_row)?;

                if max_index != 0 {
                    if !self.is_speeching {
                        self.start_offset = self.offset as f64;
                        self.is_speeching = true;
                    }
                } else if self.is_speeching {
                    let new_segment = create_speech_segment(
                        self.start_offset,
                        self.offset,
                        self.sample_rate,
                        &self.padded_samples,
                    )?;

                    self.current_segment =
                        handle_new_segment(self.current_segment.take(), new_segment);

                    self.is_speeching = false;
                }
                self.offset += self.frame_size;
            }
        }

        Ok(())
    }
}

impl Iterator for SegmentIterator {
    type Item = Result<SpeechSegment>;

    fn next(&mut self) -> Option<Self::Item> {
        // If we've already processed the audio, there's nothing left to do.
        if self.current_position >= self.padded_samples.len() {
            return self.current_segment.take().map(Ok);
        }

        // This loop runs to completion on the first call to `next()`
        while self.current_position < self.padded_samples.len() {
            let end = (self.current_position + self.window_size).min(self.padded_samples.len());
            let window = self.padded_samples[self.current_position..end].to_vec();

            // Process the window, which updates self.current_segment internally.
            if let Err(e) = self.process_window(&window) {
                // Mark as done and return the error.
                self.current_position = self.padded_samples.len();
                return Some(Err(e));
            }

            self.current_position += self.window_size;
        }

        // After the loop, if we were in the middle of a speech segment, we need to finalize it.
        if self.is_speeching {
            let final_offset = self.samples.len() as i32;
            let new_segment = match create_speech_segment(
                self.start_offset,
                final_offset, // use the true end of samples
                self.sample_rate,
                &self.padded_samples,
            ) {
                Ok(segment) => Some(segment),
                Err(_) => None,
            };

            if let Some(segment) = new_segment {
                self.current_segment = handle_new_segment(self.current_segment.take(), segment);
            }
            self.is_speeching = false;
        }

        // Now return whatever is in current_segment. It will be taken, so the next call returns None.
        self.current_segment.take().map(Ok)
    }
}

pub fn get_segments<P: AsRef<Path>>(
    samples: &[f32],
    sample_rate: u32,
    model_path: P,
) -> Result<SegmentIterator> {
    SegmentIterator::new(samples.to_vec(), sample_rate, model_path)
}
