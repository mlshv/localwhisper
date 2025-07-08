use anyhow::Result;
// use rubato::{
//     Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
// };


pub fn resample(samples: &[f32], from_rate: u32, to_rate: u32) -> Result<Vec<f32>> {
    if from_rate == to_rate {
        return Ok(samples.to_vec());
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

    Ok(resampled)
}

// pub fn resample(input: &[f32], from_sample_rate: u32, to_sample_rate: u32) -> Result<Vec<f32>> {
//     let params = SincInterpolationParameters {
//         sinc_len: 256,
//         f_cutoff: 0.95,
//         interpolation: SincInterpolationType::Linear,
//         oversampling_factor: 256,
//         window: WindowFunction::BlackmanHarris2,
//     };

//     let mut resampler = SincFixedIn::<f32>::new(
//         to_sample_rate as f64 / from_sample_rate as f64,
//         2.0,
//         params,
//         input.len(),
//         1,
//     )?;

//     let waves_in = vec![input.to_vec()];
//     let waves_out = resampler.process(&waves_in, None)?;
//     Ok(waves_out.into_iter().next().unwrap())
// }
