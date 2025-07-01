pub fn calculate_audio_level(audio_data: &[f32]) -> f32 {
    audio_data
        .iter()
        .map(|x| x.abs())
        .max_by(|a, b| a.partial_cmp(b).unwrap())
        .unwrap_or(0.0)
}
