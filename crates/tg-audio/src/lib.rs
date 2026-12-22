pub mod denoise;
pub mod error;
pub mod wav;

pub use denoise::{
    denoise_pcm_48k_mono, denoise_wav_bytes, DenoiseStats, RNNOISE_FRAME_SIZE, TARGET_SAMPLE_RATE,
};
pub use error::AudioError;
pub use wav::{decode_wav_pcm16_mono, encode_wav_pcm16_mono, resample_linear};

#[cfg(test)]
mod tests {
    use super::*;
    use tg_core::settings::NoiseSuppressionLevel;

    #[test]
    fn test_wav_encode_decode_roundtrip() {
        // Generate a 440 Hz test tone at 48000 Hz for 0.1s
        let sample_rate = 48_000;
        let num_samples = 4800;
        let mut original = Vec::with_capacity(num_samples);
        for i in 0..num_samples {
            let t = (i as f32) / (sample_rate as f32);
            let s = (t * 440.0 * 2.0 * std::f32::consts::PI).sin() * 0.8;
            original.push(s);
        }

        let wav_bytes = encode_wav_pcm16_mono(&original, sample_rate);
        assert!(!wav_bytes.is_empty());
        assert_eq!(&wav_bytes[0..4], b"RIFF");
        assert_eq!(&wav_bytes[8..12], b"WAVE");

        let (decoded, decoded_rate) = decode_wav_pcm16_mono(&wav_bytes).expect("decode failed");
        assert_eq!(decoded_rate, sample_rate);
        assert_eq!(decoded.len(), original.len());

        // Check fidelity within 16-bit quantization error (< 1/32767)
        for (orig, dec) in original.iter().zip(decoded.iter()) {
            assert!(
                (orig - dec).abs() < 0.001,
                "quantization diff too large: {orig} vs {dec}"
            );
        }
    }

    #[test]
    fn test_rnnoise_reduces_stationary_noise() {
        // Generate 1 second (48000 samples) of deterministic stationary noise using LCG (no external rand crate)
        let num_samples = 48_000;
        let mut noise = Vec::with_capacity(num_samples);
        let mut lcg_state: u64 = 0x1234_5678_9ABC_DEF0;
        let mut filter = 0.0f32;

        for _ in 0..num_samples {
            lcg_state = lcg_state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            // Normalized pseudo-random float between -0.25 and +0.25
            let raw = ((lcg_state >> 32) as u32 as f32 / u32::MAX as f32) * 0.5 - 0.25;
            // Stationary low-pass background noise model (e.g. mic / ambient rumble)
            filter = filter * 0.85 + raw * 0.15;
            noise.push(filter);
        }

        let (cleaned, stats) = denoise_pcm_48k_mono(&noise, NoiseSuppressionLevel::Max);

        assert_eq!(stats.frames_processed, 100);
        assert_eq!(cleaned.len(), num_samples);
        assert!(
            stats.output_rms < stats.input_rms * 0.6,
            "RNNoise did not reduce noise enough: input RMS = {}, output RMS = {}, ratio = {}",
            stats.input_rms,
            stats.output_rms,
            stats.output_rms / stats.input_rms
        );
    }

    #[test]
    fn test_rnnoise_off_is_passthrough() {
        let input = vec![0.1, -0.2, 0.3, -0.4, 0.5];
        let (output, stats) = denoise_pcm_48k_mono(&input, NoiseSuppressionLevel::Off);

        assert_eq!(output, input);
        assert_eq!(stats.frames_processed, 1);
        assert!((stats.input_rms - stats.output_rms).abs() < 1e-6);
        assert_eq!(stats.avg_vad_prob, 0.0);
    }

    #[test]
    fn test_audio_malformed_and_zero_rate_wav_safe() {
        // 1. Empty buffer
        assert!(decode_wav_pcm16_mono(&[]).is_err());
        assert!(denoise_wav_bytes(&[], NoiseSuppressionLevel::Soft).is_err());

        // 2. Truncated header
        let truncated = b"RIFF\x10\x00\x00\x00WAVE";
        assert!(decode_wav_pcm16_mono(truncated).is_err());

        // 3. Header with sample_rate = 0
        let mut zero_rate_wav = Vec::new();
        zero_rate_wav.extend_from_slice(b"RIFF\x24\x00\x00\x00WAVE");
        zero_rate_wav.extend_from_slice(b"fmt \x10\x00\x00\x00");
        zero_rate_wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        zero_rate_wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        zero_rate_wav.extend_from_slice(&0u32.to_le_bytes()); // sample_rate = 0!
        zero_rate_wav.extend_from_slice(&0u32.to_le_bytes()); // byte_rate
        zero_rate_wav.extend_from_slice(&2u16.to_le_bytes()); // block_align
        zero_rate_wav.extend_from_slice(&16u16.to_le_bytes()); // bits_per_sample
        zero_rate_wav.extend_from_slice(b"data\x00\x00\x00\x00");
        assert!(decode_wav_pcm16_mono(&zero_rate_wav).is_err());

        // 4. Resample with zero rates must be a safe passthrough without panic or NaN
        let res1 = resample_linear(&[0.5, -0.5], 0, 48000);
        assert_eq!(res1, vec![0.5, -0.5]);
        let res2 = resample_linear(&[0.5, -0.5], 48000, 0);
        assert_eq!(res2, vec![0.5, -0.5]);
    }

    #[test]
    fn test_step29_soft_mode_attenuates_noise_and_preserves_length() {
        let num_samples = 24_123;
        let mut noise = Vec::with_capacity(num_samples);
        let mut lcg_state: u64 = 0xCAFE_BABE_1234_5678;
        let mut filter = 0.0f32;
        for _ in 0..num_samples {
            lcg_state = lcg_state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let raw = ((lcg_state >> 32) as u32 as f32 / u32::MAX as f32) * 0.4 - 0.2;
            filter = filter * 0.8 + raw * 0.2;
            noise.push(filter);
        }

        let (soft_out, soft_stats) = denoise_pcm_48k_mono(&noise, NoiseSuppressionLevel::Soft);
        assert_eq!(soft_out.len(), num_samples);
        assert!(soft_out.iter().all(|s| s.is_finite()));
        assert!(
            soft_stats.output_rms < soft_stats.input_rms * 0.45,
            "Soft mode leaked too much noise: in={}, out={}",
            soft_stats.input_rms,
            soft_stats.output_rms
        );
    }
}
