use crate::error::AudioError;

/// Encodes mono f32 samples in range [-1.0, 1.0] to a standard 16-bit PCM mono WAV file.
pub fn encode_wav_pcm16_mono(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let num_samples = samples.len();
    let data_bytes_len = num_samples.saturating_mul(2);
    let riff_size = data_bytes_len.saturating_add(36);

    let mut out = Vec::with_capacity(data_bytes_len.saturating_add(44));

    // RIFF chunk descriptor
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size.min(u32::MAX as usize) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");

    // "fmt " sub-chunk
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // sub-chunk size 16 for PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // AudioFormat 1 = PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // NumChannels = 1 (mono)
    out.extend_from_slice(&sample_rate.to_le_bytes()); // SampleRate
    let byte_rate = sample_rate.saturating_mul(2);
    out.extend_from_slice(&byte_rate.to_le_bytes()); // ByteRate = SampleRate * NumChannels * BitsPerSample/8
    out.extend_from_slice(&2u16.to_le_bytes()); // BlockAlign = NumChannels * BitsPerSample/8
    out.extend_from_slice(&16u16.to_le_bytes()); // BitsPerSample = 16

    // "data" sub-chunk
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes_len.min(u32::MAX as usize) as u32).to_le_bytes());

    for &sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let s16 = (clamped * 32767.0).round() as i16;
        out.extend_from_slice(&s16.to_le_bytes());
    }

    out
}

/// Decodes standard PCM 16-bit WAV bytes, returning mono f32 samples in range [-1.0, 1.0] and sample rate.
/// Skips metadata/JUNK/LIST chunks gracefully and downmixes stereo to mono if necessary.
#[allow(clippy::chunks_exact_to_as_chunks)]
pub fn decode_wav_pcm16_mono(wav_bytes: &[u8]) -> Result<(Vec<f32>, u32), AudioError> {
    if wav_bytes.len() < 12 {
        return Err(AudioError::InvalidWav("File too small for WAV header".into()));
    }

    if &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err(AudioError::InvalidWav("Missing RIFF/WAVE signature".into()));
    }

    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut format_tag = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    let mut offset = 12;
    while offset + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[offset..offset + 4];
        let chunk_size = u32::from_le_bytes(
            wav_bytes[offset + 4..offset + 8]
                .try_into()
                .map_err(|_| AudioError::InvalidWav("Corrupted chunk size".into()))?,
        ) as usize;
        offset += 8;

        let chunk_end = offset.saturating_add(chunk_size).min(wav_bytes.len());
        let current_chunk_data = &wav_bytes[offset..chunk_end];

        if chunk_id == b"fmt " {
            if current_chunk_data.len() < 16 {
                return Err(AudioError::InvalidWav("fmt chunk too small".into()));
            }
            format_tag = u16::from_le_bytes([current_chunk_data[0], current_chunk_data[1]]);
            channels = u16::from_le_bytes([current_chunk_data[2], current_chunk_data[3]]);
            sample_rate = u32::from_le_bytes([
                current_chunk_data[4],
                current_chunk_data[5],
                current_chunk_data[6],
                current_chunk_data[7],
            ]);
            bits_per_sample = u16::from_le_bytes([current_chunk_data[14], current_chunk_data[15]]);
            if format_tag == 0xFFFE {
                // WAVE_FORMAT_EXTENSIBLE: verify KSDATAFORMAT_SUBTYPE_PCM GUID at offset 24..40
                const PCM_SUBFORMAT_GUID: [u8; 16] = [
                    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00,
                    0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
                ];
                if current_chunk_data.len() < 40 || current_chunk_data[24..40] != PCM_SUBFORMAT_GUID {
                    return Err(AudioError::UnsupportedFormat(
                        "Unsupported WAVE_FORMAT_EXTENSIBLE subformat (only PCM supported)".into(),
                    ));
                }
            }
        } else if chunk_id == b"data" {
            data_slice = Some(current_chunk_data);
        }

        offset = chunk_end;
        if chunk_size % 2 == 1 && offset < wav_bytes.len() {
            offset += 1; // 2-byte word alignment padding
        }
    }

    if channels == 0 || sample_rate == 0 {
        return Err(AudioError::InvalidWav("Missing or incomplete fmt chunk".into()));
    }

    // Format 1 is PCM. Format 0xFFFE is extensible PCM.
    if format_tag != 1 && format_tag != 0xFFFE {
        return Err(AudioError::UnsupportedFormat(format!(
            "Unsupported WAV format tag: {format_tag} (only PCM supported)"
        )));
    }

    if bits_per_sample != 16 {
        return Err(AudioError::UnsupportedFormat(format!(
            "Only 16-bit PCM is currently supported, got: {bits_per_sample}-bit"
        )));
    }
    if !(8_000..=192_000).contains(&sample_rate) {
        return Err(AudioError::UnsupportedFormat(format!(
            "Unsupported WAV sample_rate: {sample_rate} Hz (expected 8000..=192000)"
        )));
    }

    let raw_data = data_slice.ok_or_else(|| AudioError::InvalidWav("Missing data chunk".into()))?;
    if raw_data.is_empty() {
        return Err(AudioError::EmptyData);
    }

    let bytes_per_sample = 2; // 16-bit = 2 bytes
    let block_align = channels as usize * bytes_per_sample;
    if block_align == 0 {
        return Err(AudioError::InvalidWav("Invalid block align: zero channels".into()));
    }
    const MAX_DECODE_FRAMES: usize = 48_000 * 600; // 10 min @ 48kHz hard cap against OOM
    let total_frames = raw_data.len() / block_align;
    if total_frames == 0 {
        return Err(AudioError::EmptyData);
    }
    if total_frames > MAX_DECODE_FRAMES {
        return Err(AudioError::InvalidWav(format!(
            "WAV exceeds maximum frame limit ({total_frames} > {MAX_DECODE_FRAMES})"
        )));
    }

    let mut samples = Vec::with_capacity(total_frames);

    if channels == 1 {
        for chunk in raw_data.chunks_exact(2) {
            let s16 = i16::from_le_bytes([chunk[0], chunk[1]]);
            samples.push(s16 as f32 / 32768.0);
        }
    } else if channels == 2 {
        for chunk in raw_data.chunks_exact(4) {
            let left = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
            let right = i16::from_le_bytes([chunk[2], chunk[3]]) as f32 / 32768.0;
            samples.push((left + right) * 0.5);
        }
    } else {
        return Err(AudioError::UnsupportedFormat(format!(
            "Unsupported channel count: {channels} (expected 1 or 2)"
        )));
    }

    Ok((samples, sample_rate))
}

/// Linear interpolation resampler for f32 mono audio.
pub fn resample_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || samples.is_empty() || from_rate == 0 || to_rate == 0 {
        return samples.to_vec();
    }

    const MAX_RESAMPLE_SAMPLES: usize = 48_000 * 600; // 10 min @ 48kHz hard cap against OOM
    let ratio = from_rate as f64 / to_rate as f64;
    let raw_out_len = ((samples.len() as f64) * (to_rate as f64) / (from_rate as f64)).round();
    if !raw_out_len.is_finite() || raw_out_len <= 0.0 {
        return Vec::new();
    }
    let out_len = (raw_out_len as usize).min(MAX_RESAMPLE_SAMPLES);
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;

        if idx + 1 < samples.len() {
            let s0 = samples[idx];
            let s1 = samples[idx + 1];
            out.push(s0 * (1.0 - frac) + s1 * frac);
        } else if idx < samples.len() {
            out.push(samples[idx]);
        } else {
            out.push(*samples.last().unwrap_or(&0.0));
        }
    }

    out
}
