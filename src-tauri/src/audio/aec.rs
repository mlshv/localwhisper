//! Simple NLMS AEC implementation for echo cancellation.

/// Default filter length (number of taps)
const DEFAULT_FILTER_LENGTH: usize = 128;
/// Default learning rate (step size)
const DEFAULT_MU: f32 = 0.1;
/// Default regularization parameter
const DEFAULT_EPSILON: f32 = 1e-6;

/// Simple NLMS (Normalized Least Mean Squares) AEC for far-end echo suppression
pub struct NlmsAecSpec {
    /// Adaptive filter coefficients
    filter_taps: Vec<f32>,
    /// Far-end signal buffer (for delay)
    far_buffer: Vec<f32>,
    /// Step size parameter (learning rate)
    mu: f32,
    /// Regularization parameter to avoid division by zero
    epsilon: f32,
}

impl NlmsAecSpec {
    /// Create new NLMS AEC with default parameters
    pub fn new() -> Self {
        Self::with_params(DEFAULT_FILTER_LENGTH, DEFAULT_MU, DEFAULT_EPSILON)
    }
    
    /// Create NLMS AEC with custom parameters
    pub fn with_params(filter_length: usize, mu: f32, epsilon: f32) -> Self {
        assert!(filter_length > 0, "Filter length must be positive");
        assert!(mu > 0.0 && mu < 1.0, "Learning rate must be between 0 and 1");
        assert!(epsilon > 0.0, "Epsilon must be positive");
        
        Self {
            filter_taps: vec![0.0; filter_length],
            far_buffer: vec![0.0; filter_length],
            mu,
            epsilon,
        }
    }
    
    /// Get filter parameters
    pub fn params(&self) -> (usize, f32, f32) {
        (self.filter_taps.len(), self.mu, self.epsilon)
    }
    
    /// Process audio samples through the AEC
    pub fn process(&mut self, mic: &[f32], far: &[f32]) -> Vec<f32> {
        if mic.is_empty() || far.is_empty() {
            return mic.to_vec();
        }
        
        let mut output = Vec::with_capacity(mic.len());
        
        for (mic_sample, far_sample) in mic.iter().zip(far.iter()) {
            // Update far-end buffer (shift and insert new sample)
            self.far_buffer.rotate_right(1);
            self.far_buffer[0] = *far_sample;
            
            // Estimate echo using current filter (dot product)
            let echo_estimate: f32 = self.filter_taps.iter()
                .zip(self.far_buffer.iter())
                .map(|(tap, far_val)| tap * far_val)
                .sum();
            
            // Calculate error (desired = mic - echo)
            let error = mic_sample - echo_estimate;
            
            // Calculate normalization factor (power of far-end signal)
            let power: f32 = self.far_buffer.iter().map(|x| x * x).sum();
            let normalized_power = power + self.epsilon;
            
            // Update filter coefficients using NLMS algorithm
            let step_size = self.mu / normalized_power;
            for (tap, far_val) in self.filter_taps.iter_mut().zip(self.far_buffer.iter()) {
                *tap += step_size * error * far_val;
            }
            
            output.push(error);
        }
        
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aec_reduces_far_end_leakage_on_synthetic() {
        let sr = 16000usize;
        let n = sr / 2;
        let mut far = vec![0.0f32; n];
        for i in 0..n { far[i] = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr as f32).sin(); }
        let mut mic = far.clone();
        // add some noise
        for i in 0..n { mic[i] += 0.05 * ((i as f32 * 0.01).sin()); }

        let before_power: f32 = mic.iter().map(|x| x * x).sum::<f32>() / n as f32;
        let mut aec = NlmsAecSpec::new();
        let out = aec.process(&mic, &far);
        let after_power: f32 = out.iter().map(|x| x * x).sum::<f32>() / n as f32;

        // TDD: This test should fail initially, then pass after implementation
        assert!(after_power < before_power * 0.8, "expected AEC to reduce power by at least 20%");
    }

    #[test]
    fn aec_handles_no_correlation_gracefully() {
        let sr = 16000usize;
        let n = sr / 2;
        
        // Far-end signal (sine wave)
        let mut far = vec![0.0f32; n];
        for i in 0..n { far[i] = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr as f32).sin(); }
        
        // Mic signal (different frequency - no correlation)
        let mut mic = vec![0.0f32; n];
        for i in 0..n { mic[i] = (2.0 * std::f32::consts::PI * 880.0 * i as f32 / sr as f32).sin(); }

        let mut aec = NlmsAecSpec::new();
        let out = aec.process(&mic, &far);
        
        // When there's no correlation, AEC should not significantly alter the signal
        let mic_power: f32 = mic.iter().map(|x| x * x).sum::<f32>() / n as f32;
        let out_power: f32 = out.iter().map(|x| x * x).sum::<f32>() / n as f32;
        
        assert!((out_power / mic_power - 1.0).abs() < 0.2, "AEC should preserve uncorrelated signals");
    }

    #[test]
    fn aec_reduces_correlation_with_delay() {
        let sr = 16000usize;
        let n = sr / 2;
        let delay_samples = sr / 100; // 10ms delay
        
        // Far-end signal
        let mut far = vec![0.0f32; n];
        for i in 0..n { far[i] = (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr as f32).sin(); }
        
        // Mic signal = delayed + attenuated far-end + noise
        let mut mic = vec![0.0f32; n];
        for i in delay_samples..n {
            mic[i] = 0.7 * far[i - delay_samples] + 0.1 * ((i as f32 * 0.02).sin());
        }

        // Calculate cross-correlation before AEC
        let before_corr = calculate_cross_correlation(&mic, &far);
        
        let mut aec = NlmsAecSpec::new();
        let out = aec.process(&mic, &far);
        
        // Calculate cross-correlation after AEC
        let after_corr = calculate_cross_correlation(&out, &far);
        
        assert!(after_corr < before_corr * 0.5, "AEC should reduce cross-correlation");
    }

    fn calculate_cross_correlation(x: &[f32], y: &[f32]) -> f32 {
        let n = x.len().min(y.len());
        let x_mean: f32 = x[..n].iter().sum::<f32>() / n as f32;
        let y_mean: f32 = y[..n].iter().sum::<f32>() / n as f32;
        
        let mut numerator = 0.0;
        let mut x_var = 0.0;
        let mut y_var = 0.0;
        
        for i in 0..n {
            let x_centered = x[i] - x_mean;
            let y_centered = y[i] - y_mean;
            numerator += x_centered * y_centered;
            x_var += x_centered * x_centered;
            y_var += y_centered * y_centered;
        }
        
        if x_var == 0.0 || y_var == 0.0 {
            0.0
        } else {
            (numerator / (x_var * y_var).sqrt()).abs()
        }
    }
}


