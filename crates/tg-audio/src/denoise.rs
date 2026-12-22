use crate::error::AudioError;
use crate::wav::{decode_wav_pcm16_mono, encode_wav_pcm16_mono, resample_linear};
use tg_core::settings::NoiseSuppressionLevel;

pub const TARGET_SAMPLE_RATE: u32 = 48_000;
pub const RNNOISE_FRAME_SIZE: usize = 480;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DenoiseStats {
    pub frames_processed: usize,
    pub input_rms: f32,
    pub output_rms: f32,
    pub avg_vad_prob: f32,
}

fn calculate_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = samples.iter().map(|&s| s * s).sum();
    (sum_sq / samples.len() as f32).sqrt()
}

/// 2nd-order Butterworth high-pass filter at 80 Hz (48 kHz) to remove rumble/DC before RNNoise.
fn highpass_80hz_48k(samples: &[f32]) -> Vec<f32> {
    let omega = 2.0 * std::f32::consts::PI * 80.0 / (TARGET_SAMPLE_RATE as f32);
    let (sin_w, cos_w) = omega.sin_cos();
    let alpha = sin_w / (2.0 * std::f32::consts::SQRT_2);
    let a0 = 1.0 + alpha;
    let b0 = ((1.0 + cos_w) * 0.5) / a0;
    let b1 = -(1.0 + cos_w) / a0;
    let b2 = b0;
    let a1 = (-2.0 * cos_w) / a0;
    let a2 = (1.0 - alpha) / a0;

    let mut out = Vec::with_capacity(samples.len());
    let mut z1 = 0.0f32;
    let mut z2 = 0.0f32;
    for &x in samples {
        let y = b0 * x + z1;
        z1 = b1 * x - a1 * y + z2;
        z2 = b2 * x - a2 * y;
        out.push(y);
    }
    out
}

/// Denoises 48 kHz mono PCM samples using pure-Rust RNNoise (`nnnoiseless`).
/// Applies 80 Hz high-pass filtering, compensates for the 480-sample overlap-add
/// algorithmic delay so `Soft` mixing has zero comb-filtering, and flushes the final frame.
#[allow(clippy::needless_range_loop)]
pub fn denoise_pcm_48k_mono(
    samples: &[f32],
    level: NoiseSuppressionLevel,
) -> (Vec<f32>, DenoiseStats) {
    let input_rms = calculate_rms(samples);

    if samples.is_empty() {
        return (
            Vec::new(),
            DenoiseStats {
                frames_processed: 0,
                input_rms: 0.0,
                output_rms: 0.0,
                avg_vad_prob: 0.0,
            },
        );
    }

    let num_frames = samples.len().div_ceil(RNNOISE_FRAME_SIZE);

    if level == NoiseSuppressionLevel::Off {
        return (
            samples.to_vec(),
            DenoiseStats {
                frames_processed: num_frames,
                input_rms,
                output_rms: input_rms,
                avg_vad_prob: 0.0,
            },
        );
    }

    let hp_samples = highpass_80hz_48k(samples);
    let mut state = nnnoiseless::DenoiseState::new();
    // Feed num_frames + 1 flush frame so the 480-sample RNNoise lookahead tail is fully emitted
    let total_frames = num_frames + 1;
    let mut cleaned_all = Vec::with_capacity(total_frames * RNNOISE_FRAME_SIZE);
    let mut total_vad_prob = 0.0f32;

    let mut in_frame = [0.0f32; RNNOISE_FRAME_SIZE];
    let mut out_frame = [0.0f32; RNNOISE_FRAME_SIZE];

    for frame_idx in 0..total_frames {
        let frame_start = frame_idx * RNNOISE_FRAME_SIZE;

        for i in 0..RNNOISE_FRAME_SIZE {
            let sample_idx = frame_start + i;
            if sample_idx < hp_samples.len() {
                // Critical nnnoiseless requirement: scale to i16 range
                in_frame[i] = hp_samples[sample_idx] * 32767.0;
            } else {
                in_frame[i] = 0.0;
            }
        }

        let vad_prob = state.process_frame(&mut out_frame, &in_frame);
        if frame_idx < num_frames {
            total_vad_prob += vad_prob;
        }

        for i in 0..RNNOISE_FRAME_SIZE {
            cleaned_all.push((out_frame[i] / 32767.0).clamp(-1.0, 1.0));
        }
    }

    let mut out_samples = Vec::with_capacity(samples.len());
    for idx in 0..samples.len() {
        // Align cleaned output by skipping the 480-sample lead-in delay
        let cleaned = cleaned_all
            .get(idx + RNNOISE_FRAME_SIZE)
            .copied()
            .unwrap_or(0.0);
        let original_hp = hp_samples[idx];
        let mixed = match level {
            NoiseSuppressionLevel::Off => samples[idx],
            NoiseSuppressionLevel::Soft => 0.90 * cleaned + 0.10 * original_hp,
            NoiseSuppressionLevel::Max => cleaned,
        };
        out_samples.push(mixed.clamp(-1.0, 1.0));
    }

    let output_rms = calculate_rms(&out_samples);
    let avg_vad_prob = if num_frames > 0 {
        total_vad_prob / num_frames as f32
    } else {
        0.0
    };

    (
        out_samples,
        DenoiseStats {
            frames_processed: num_frames,
            input_rms,
            output_rms,
            avg_vad_prob,
        },
    )
}

/// High-level WAV denoiser: decodes WAV, resamples to 48 kHz if needed,
/// applies RNNoise suppression at the requested level, and encodes back to 48 kHz mono WAV.
pub fn denoise_wav_bytes(
    wav_bytes: &[u8],
    level: NoiseSuppressionLevel,
) -> Result<(Vec<u8>, DenoiseStats), AudioError> {
    let (samples, sample_rate) = decode_wav_pcm16_mono(wav_bytes)?;

    // Guard against excessive length (max 120 seconds to prevent OOM)
    let max_samples = sample_rate.saturating_mul(120) as usize;
    if samples.len() > max_samples {
        return Err(AudioError::InvalidWav(
            "Audio exceeds maximum supported duration of 120 seconds".into(),
        ));
    }

    let samples_48k = if sample_rate != TARGET_SAMPLE_RATE {
        resample_linear(&samples, sample_rate, TARGET_SAMPLE_RATE)
    } else {
        samples
    };
    if samples_48k.len() > (TARGET_SAMPLE_RATE as usize).saturating_mul(120) {
        return Err(AudioError::InvalidWav(
            "Resampled audio exceeds maximum supported duration of 120 seconds".into(),
        ));
    }

    let (denoised_samples, stats) = denoise_pcm_48k_mono(&samples_48k, level);
    let out_wav = encode_wav_pcm16_mono(&denoised_samples, TARGET_SAMPLE_RATE);

    Ok((out_wav, stats))
}
