pub fn calculate_audio_level(audio_data: &[f32]) -> f32 {
    audio_data
        .iter()
        .map(|x| x.abs())
        .max_by(|a, b| a.partial_cmp(b).unwrap())
        .unwrap_or(0.0)
}

pub fn calculate_rms_level(audio_data: &[f32]) -> f32 {
    if audio_data.is_empty() {
        return 0.0;
    }
    
    let sum_squares: f32 = audio_data.iter().map(|x| x * x).sum();
    (sum_squares / audio_data.len() as f32).sqrt()
}

pub fn calculate_rms_percentage(audio_data: &[f32]) -> f32 {
    let rms = calculate_rms_level(audio_data);
    // scale RMS to percentage - RMS values are typically much lower than peak
    // so we amplify the result to get a more usable range
    (rms * 500.0).min(100.0)
}
