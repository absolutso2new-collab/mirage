pub mod ipc;
pub mod metadata;
pub mod models;
pub mod premium;
pub mod settings;

use base64::Engine as _;
use flate2::read::GzDecoder;
use std::io::Read as _;

/// Название приложения.
pub const APP_NAME: &str = "Mirage";

/// Версия ядра клиента.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Проверка готовности базового модуля.
pub fn health_check() -> &'static str {
    "tg-core:ok"
}

/// Deterministic two-hex-digit directory shard for avatar files by `peer_id`.
pub fn cache_avatar_prefix(peer_id: i64) -> String {
    format!("{:02x}", peer_id.unsigned_abs() & 0xff)
}

/// Normalizes requested avatar size to `"small"` or `"big"`.
pub fn normalize_avatar_size(size: &str) -> &'static str {
    if size.eq_ignore_ascii_case("big") {
        "big"
    } else {
        "small"
    }
}

/// Immutable filename for a peer avatar keyed by `(peer_id, photo_id, size)`.
pub fn cache_avatar_filename(peer_id: i64, photo_id: i64, size: &str) -> String {
    format!("{peer_id}_{photo_id}_{}.jpg", normalize_avatar_size(size))
}

/// Relative cache path inside `cache_root` (`avatars/{prefix}/{peer_id}_{photo_id}_{size}.jpg`).
pub fn cache_avatar_rel_path(peer_id: i64, photo_id: i64, size: &str) -> String {
    format!(
        "avatars/{}/{}",
        cache_avatar_prefix(peer_id),
        cache_avatar_filename(peer_id, photo_id, size)
    )
}

/// Reconstructs a valid JFIF JPEG from Telegram MTProto `stripped_thumb` bytes.
/// Matches `grammers_client::media::photo_sizes::StrippedSize::data()`.
pub fn stripped_thumb_to_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 3 || bytes[0] != 0x01 {
        return None;
    }

    let mut real = vec![
        0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46, 0x00, 0x01, 0x01, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0xff, 0xdb, 0x00, 0x43, 0x00, 0x28, 0x1c, 0x1e, 0x23, 0x1e,
        0x19, 0x28, 0x23, 0x21, 0x23, 0x2d, 0x2b, 0x28, 0x30, 0x3c, 0x64, 0x41, 0x3c, 0x37, 0x37,
        0x3c, 0x7b, 0x58, 0x5d, 0x49, 0x64, 0x91, 0x80, 0x99, 0x96, 0x8f, 0x80, 0x8c, 0x8a, 0xa0,
        0xb4, 0xe6, 0xc3, 0xa0, 0xaa, 0xda, 0xad, 0x8a, 0x8c, 0xc8, 0xff, 0xcb, 0xda, 0xee, 0xf5,
        0xff, 0xff, 0xff, 0x9b, 0xc1, 0xff, 0xff, 0xff, 0xfa, 0xff, 0xe6, 0xfd, 0xff, 0xf8, 0xff,
        0xdb, 0x00, 0x43, 0x01, 0x2b, 0x2d, 0x2d, 0x3c, 0x35, 0x3c, 0x76, 0x41, 0x41, 0x76, 0xf8,
        0xa5, 0x8c, 0xa5, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8,
        0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8,
        0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8, 0xf8,
        0xf8, 0xf8, 0xf8, 0xf8, 0xff, 0xc0, 0x00, 0x11, 0x08, 0x00, 0x00, 0x00, 0x00, 0x03, 0x01,
        0x22, 0x00, 0x02, 0x11, 0x01, 0x03, 0x11, 0x01, 0xff, 0xc4, 0x00, 0x1f, 0x00, 0x00, 0x01,
        0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5,
        0x10, 0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05, 0x05, 0x04, 0x04, 0x00, 0x00,
        0x01, 0x7d, 0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13,
        0x51, 0x61, 0x07, 0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xa1, 0x08, 0x23, 0x42, 0xb1, 0xc1,
        0x15, 0x52, 0xd1, 0xf0, 0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0a, 0x16, 0x17, 0x18, 0x19,
        0x1a, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43,
        0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a,
        0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79,
        0x7a, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97,
        0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4,
        0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2, 0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca,
        0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8, 0xd9, 0xda, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6,
        0xe7, 0xe8, 0xe9, 0xea, 0xf1, 0xf2, 0xf3, 0xf4, 0xf5, 0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff,
        0xc4, 0x00, 0x1f, 0x01, 0x00, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09,
        0x0a, 0x0b, 0xff, 0xc4, 0x00, 0xb5, 0x11, 0x00, 0x02, 0x01, 0x02, 0x04, 0x04, 0x03, 0x04,
        0x07, 0x05, 0x04, 0x04, 0x00, 0x01, 0x02, 0x77, 0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05,
        0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71, 0x13, 0x22, 0x32, 0x81, 0x08, 0x14,
        0x42, 0x91, 0xa1, 0xb1, 0xc1, 0x09, 0x23, 0x33, 0x52, 0xf0, 0x15, 0x62, 0x72, 0xd1, 0x0a,
        0x16, 0x24, 0x34, 0xe1, 0x25, 0xf1, 0x17, 0x18, 0x19, 0x1a, 0x26, 0x27, 0x28, 0x29, 0x2a,
        0x35, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x53,
        0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6a,
        0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7a, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88,
        0x89, 0x8a, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9a, 0xa2, 0xa3, 0xa4, 0xa5,
        0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xb2, 0xb3, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0xb9, 0xba, 0xc2,
        0xc3, 0xc4, 0xc5, 0xc6, 0xc7, 0xc8, 0xc9, 0xca, 0xd2, 0xd3, 0xd4, 0xd5, 0xd6, 0xd7, 0xd8,
        0xd9, 0xda, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xe8, 0xe9, 0xea, 0xf2, 0xf3, 0xf4, 0xf5,
        0xf6, 0xf7, 0xf8, 0xf9, 0xfa, 0xff, 0xda, 0x00, 0x0c, 0x03, 0x01, 0x00, 0x02, 0x11, 0x03,
        0x11, 0x00, 0x3f, 0x00,
    ];
    real[164] = bytes[1];
    real[166] = bytes[2];
    real.extend_from_slice(&bytes[3..]);
    real.extend_from_slice(&[0xff, 0xd9]);
    Some(real)
}

/// Converts MTProto `stripped_thumb` bytes directly into a `data:image/jpeg;base64,...` URI.
pub fn stripped_thumb_to_data_uri(bytes: &[u8]) -> Option<String> {
    let jpeg = stripped_thumb_to_jpeg(bytes)?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg);
    Some(format!("data:image/jpeg;base64,{b64}"))
}

/// Decodes Telegram MTProto packed 5-bit voice waveform (`0..=31` samples).
/// Matches `tdesktop` `documentWaveformDecode`.
pub fn decode_waveform_5bit(bytes: &[u8]) -> Vec<u8> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let values_count = (bytes.len() * 8) / 5;
    let mut out = Vec::with_capacity(values_count);
    for i in 0..values_count {
        let bit_offset = i * 5;
        let byte_index = bit_offset / 8;
        let bit_shift = bit_offset % 8;
        let b0 = bytes[byte_index] as u16;
        let b1 = bytes.get(byte_index + 1).copied().unwrap_or(0) as u16;
        let packed = b0 | (b1 << 8);
        out.push(((packed >> bit_shift) & 0x1f) as u8);
    }
    out
}

/// Resamples decoded `0..=31` waveform values to `target_bars` using max-peak bucketing.
pub fn resample_waveform(values: &[u8], target_bars: usize) -> Vec<u8> {
    if target_bars == 0 {
        return Vec::new();
    }
    if values.is_empty() {
        return vec![0; target_bars];
    }
    let n = values.len();
    let mut out = Vec::with_capacity(target_bars);
    if n >= target_bars {
        for b in 0..target_bars {
            let start = (b * n) / target_bars;
            let end = (((b + 1) * n) / target_bars).max(start + 1).min(n);
            let peak = values[start..end]
                .iter()
                .copied()
                .max()
                .unwrap_or(0)
                .min(31);
            out.push(peak);
        }
    } else {
        for b in 0..target_bars {
            let idx = ((b * n) / target_bars).min(n - 1);
            out.push(values[idx].min(31));
        }
    }
    out
}

/// Packs `0..=31` waveform bar values into Telegram's 5-bit little-endian bitstream.
/// Symmetric with [`decode_waveform_5bit`] and compatible with `tdesktop` `documentWaveformEncode`.
pub fn encode_waveform_5bit(values: &[u8]) -> Vec<u8> {
    if values.is_empty() {
        return Vec::new();
    }
    let total_bits = values.len() * 5;
    let total_bytes = total_bits.div_ceil(8);
    let mut out = vec![0u8; total_bytes];
    for (i, &val) in values.iter().enumerate() {
        let clamped = val.min(31) as u16;
        let bit_offset = i * 5;
        let byte_index = bit_offset / 8;
        let bit_shift = bit_offset % 8;
        let shifted = clamped << bit_shift;
        out[byte_index] |= (shifted & 0xff) as u8;
        if bit_shift > 3 && byte_index + 1 < out.len() {
            out[byte_index + 1] |= (shifted >> 8) as u8;
        }
    }
    out
}

/// Computes `target_bars` 5-bit (`0..=31`) waveform heights from mono PCM16 samples,
/// normalized to the 95th percentile bucket peak so speech levels stay clear and consistent.
pub fn compute_waveform_from_pcm16(samples: &[i16], target_bars: usize) -> Vec<u8> {
    if target_bars == 0 {
        return Vec::new();
    }
    if samples.is_empty() {
        return vec![0; target_bars];
    }
    let n = samples.len();
    let mut peaks = Vec::with_capacity(target_bars);
    for b in 0..target_bars {
        let start = (b * n) / target_bars;
        let end = (((b + 1) * n) / target_bars).max(start + 1).min(n);
        let mut peak: u32 = 0;
        for &s in &samples[start..end] {
            let abs = (s as i32).unsigned_abs();
            if abs > peak {
                peak = abs;
            }
        }
        peaks.push(peak);
    }
    let mut sorted = peaks.clone();
    sorted.sort_unstable();
    let p95_idx = ((sorted.len().saturating_sub(1)) * 95) / 100;
    let norm = sorted.get(p95_idx).copied().unwrap_or(0).max(1200) as f32;
    peaks
        .into_iter()
        .map(|p| (((p as f32 / norm).min(1.0)) * 31.0).round() as u8)
        .collect()
}

/// Decompresses gzip-compressed `.tgs` Lottie sticker bytes into plain UTF-8 JSON bytes.
/// If `bytes` is already plain JSON, returns it verbatim after validating UTF-8 object/array framing.
pub fn gunzip_tgs_to_json(bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    const MAX_LOTTIE_JSON_BYTES: usize = 8 * 1024 * 1024;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        let decoder = GzDecoder::new(bytes);
        let mut limited = decoder.take((MAX_LOTTIE_JSON_BYTES as u64) + 1);
        let mut out = Vec::new();
        limited.read_to_end(&mut out)?;
        if out.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "decompressed .tgs is empty",
            ));
        }
        if out.len() > MAX_LOTTIE_JSON_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "decompressed .tgs exceeds size limit",
            ));
        }
        Ok(out)
    } else {
        if bytes.len() > MAX_LOTTIE_JSON_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Lottie JSON payload exceeds size limit",
            ));
        }
        let trimmed = std::str::from_utf8(bytes)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?
            .trim();
        if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "payload is neither gzip .tgs nor Lottie JSON",
            ));
        }
        Ok(bytes.to_vec())
    }
}

/// Compresses UTF-8 Lottie JSON bytes into gzip `.tgs` format.
pub fn gzip_tgs_bytes(json_bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write as _;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(json_bytes)?;
    encoder.finish()
}

#[cfg(test)]
mod block1_helper_tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write as _;

    #[test]
    fn stripped_thumb_reconstructs_valid_jfif_jpeg() {
        let raw = vec![0x01, 0x20, 0x20, 0x11, 0x22, 0x33];
        let jpeg = stripped_thumb_to_jpeg(&raw).expect("valid stripped thumb");
        assert!(jpeg.starts_with(&[0xff, 0xd8, 0xff, 0xe0]));
        assert_eq!(jpeg[164], 0x20);
        assert_eq!(jpeg[166], 0x20);
        assert!(jpeg.ends_with(&[0xff, 0xd9]));
        let uri = stripped_thumb_to_data_uri(&raw).expect("data uri");
        assert!(uri.starts_with("data:image/jpeg;base64,"));
        assert!(stripped_thumb_to_jpeg(&[0x02, 0x10, 0x10]).is_none());
    }

    #[test]
    fn waveform_5bit_decode_and_resample_matches_bit_packing() {
        let input_vals: [u8; 8] = [0, 31, 15, 16, 5, 25, 1, 30];
        let mut packed = [0u8; 5];
        for (i, &val) in input_vals.iter().enumerate() {
            let bit_pos = i * 5;
            let byte_idx = bit_pos / 8;
            let shift = bit_pos % 8;
            let shifted = (val as u16) << shift;
            packed[byte_idx] |= (shifted & 0xff) as u8;
            if shift > 3 {
                packed[byte_idx + 1] |= (shifted >> 8) as u8;
            }
        }
        let decoded = decode_waveform_5bit(&packed);
        assert_eq!(decoded, input_vals);

        let down = resample_waveform(&decoded, 4);
        assert_eq!(down, vec![31, 16, 25, 30]);
        let empty = resample_waveform(&[], 6);
        assert_eq!(empty, vec![0; 6]);
    }

    #[test]
    fn gunzip_tgs_unpacks_compressed_lottie_json() {
        let json = br#"{"v":"5.7.4","fr":60,"ip":0,"op":30,"w":160,"h":160}"#;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(json).unwrap();
        let tgs = encoder.finish().unwrap();

        let unpacked = gunzip_tgs_to_json(&tgs).expect("gunzip tgs");
        assert_eq!(unpacked, json);
        assert_eq!(gunzip_tgs_to_json(json).expect("plain json"), json);
    }

    #[test]
    fn avatar_cache_paths_shard_and_normalize() {
        assert_eq!(
            cache_avatar_rel_path(-1001234567890, 9988776655, "BIG"),
            format!(
                "avatars/{}/{}_9988776655_big.jpg",
                cache_avatar_prefix(-1001234567890),
                -1001234567890i64
            )
        );
        assert_eq!(cache_avatar_filename(42, 777, "thumb"), "42_777_small.jpg");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::MessageRecord;
    use settings::MirageSettings;

    #[test]
    fn test_core_health_check() {
        assert_eq!(APP_NAME, "Mirage");
        assert_eq!(health_check(), "tg-core:ok");
        assert!(!CORE_VERSION.is_empty());
    }

    #[test]
    fn test_settings_json_roundtrip() {
        let settings = MirageSettings::default();
        let json = serde_json::to_string_pretty(&settings).expect("serialize settings");
        let restored: MirageSettings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(settings, restored);
    }

    #[test]
    fn test_settings_backward_compatible_deserialization() {
        // Minimal older json schema from Step 4 without privacy or advanced
        let old_json = r##"{
            "ghost": {
                "hide_read_receipts": true,
                "hide_online_status": true,
                "hide_typing": true,
                "hide_story_views": true,
                "save_deleted_messages": true,
                "save_edit_history": true,
                "auto_save_ttl_media": true
            },
            "audio": {
                "rnnoise_level": "Soft",
                "high_bitrate_voice": true
            },
            "network": {
                "proxy_url": null,
                "preload_media_on_scroll": true,
                "send_photos_uncompressed": false
            },
            "theme": {
                "opacity": 0.72,
                "blur_radius": 18.0,
                "refraction_strength": 0.35,
                "water_ripple_enabled": true,
                "accent_color": "#3B82F6",
                "font_family": "Inter",
                "custom_icons_dir": null
            }
        }"##;

        let parsed: MirageSettings = serde_json::from_str(old_json).expect("parse old settings JSON");
        assert!(!parsed.privacy.passcode_enabled);
        assert!(parsed.privacy.hide_sponsored_ads);
        assert!(parsed.advanced.auto_download_private);
        assert_eq!(parsed.theme.ui_scale_percent, 100);
        assert_eq!(parsed.theme.bubble_radius, 16);
        assert_eq!(parsed.theme.deleted_label, "Удалено");
    }

    #[test]
    fn test_metadata_zalgo_and_passcode_hashing() {
        // Metadata estimation
        let est_channel = metadata::estimate_account_creation(-100123456789);
        assert_eq!(est_channel.estimated_created, "Channel / Group");
        assert!(!est_channel.is_exact);

        let est_old = metadata::estimate_account_creation(12345678);
        assert_eq!(est_old.estimated_created, "Late 2013 / Early 2014");

        let est_boundary = metadata::estimate_account_creation(50_000_500);
        assert_eq!(est_boundary.estimated_created, "2014");

        let est_recent = metadata::estimate_account_creation(7_200_000_000);
        assert_eq!(est_recent.estimated_created, "2024");

        // Zalgo stripping
        let zalgo = "H̴͋̄͒̎e̵͒͠l̵̈́͝l̵͂̈́o̸";
        let cleaned = metadata::strip_zalgo(zalgo);
        assert!(cleaned.len() < zalgo.len());

        // Cyrillic letters with single diacritic preserved
        let russian = "Привет, мир! Пойдём";
        assert_eq!(metadata::strip_zalgo(russian), russian);

        // Passcode hashing & verification
        let salt = "mirage_salt_123";
        let pass = "1234";
        let hash = metadata::hash_passcode(pass, salt);
        assert!(hash.starts_with("v2$") && hash.len() == 67);
        assert!(metadata::verify_passcode(pass, salt, &hash));
        assert!(!metadata::verify_passcode("wrong", salt, &hash));
    }

    #[test]
    fn test_message_record_json_roundtrip() {
        let msg = MessageRecord {
            chat_id: 123456,
            message_id: 999,
            sender_id: Some(42),
            sender_name: Some("Alice".to_string()),
            text: "Hello, Mirage!".to_string(),
            reply_to_msg_id: None,
            sent_at: 1700000000,
            edited_at: None,
            is_outgoing: false,
            is_deleted: false,
            deleted_at: None,
            has_media: false,
            ..Default::default()
        };
        let json = serde_json::to_string(&msg).expect("serialize message");
        let restored: MessageRecord = serde_json::from_str(&json).expect("deserialize message");
        assert_eq!(msg, restored);
    }

    #[test]
    fn test_ipc_connection_info_json_roundtrip() {
        let info = ipc::IpcConnectionInfo {
            host: "127.0.0.1".to_string(),
            port: 17420,
            token: "test-token-12345".to_string(),
            pid: 9999,
        };
        let json = serde_json::to_string(&info).expect("serialize ipc info");
        let restored: ipc::IpcConnectionInfo =
            serde_json::from_str(&json).expect("deserialize ipc info");
        assert_eq!(info, restored);
    }

    #[test]
    fn test_daemon_push_event_json_roundtrip() {
        let event = ipc::DaemonPushEvent::MessagesDeleted {
            chat_id: Some(12345),
            message_ids: vec![101, 102],
            deleted_at: 1700000001,
            hard_delete: false,
        };
        let json = serde_json::to_string(&event).expect("serialize push event");
        let restored: ipc::DaemonPushEvent =
            serde_json::from_str(&json).expect("deserialize push event");
        assert_eq!(event, restored);

        let settings_event = ipc::DaemonPushEvent::SettingsUpdated(MirageSettings::default());
        let s_json = serde_json::to_string(&settings_event).expect("serialize settings event");
        let s_restored: ipc::DaemonPushEvent =
            serde_json::from_str(&s_json).expect("deserialize settings event");
        assert_eq!(settings_event, s_restored);
    }

    #[test]
    fn test_ayugram_local_premium_emoji_roundtrip() {
        use premium::{encode_local_premium_emoji, extract_local_premium_emojis};

        let encoded = encode_local_premium_emoji("💎", 5432109876);
        assert_eq!(encoded, "[💎](tg://emoji?id=5432109876)");

        let text = format!("Hi from Mirage! Here is {encoded} and another tg://emoji?id=12345678 in text.");
        let spans = extract_local_premium_emojis(&text);
        assert_eq!(spans.len(), 2);

        assert_eq!(spans[0].document_id, 5432109876);
        assert_eq!(spans[0].fallback_emoji, "💎");
        assert_eq!(&text[spans[0].start..spans[0].end], "[💎](tg://emoji?id=5432109876)");

        assert_eq!(spans[1].document_id, 12345678);
        assert_eq!(spans[1].fallback_emoji, "✨");
        assert_eq!(&text[spans[1].start..spans[1].end], "tg://emoji?id=12345678");
    }

    #[test]
    fn test_step28_noise_suppression_serde_compat() {
        use settings::NoiseSuppressionLevel;

        assert_eq!(serde_json::to_string(&NoiseSuppressionLevel::Off).unwrap(), "\"off\"");
        assert_eq!(serde_json::to_string(&NoiseSuppressionLevel::Soft).unwrap(), "\"soft\"");
        assert_eq!(serde_json::to_string(&NoiseSuppressionLevel::Max).unwrap(), "\"max\"");

        assert_eq!(
            serde_json::from_str::<NoiseSuppressionLevel>("\"off\"").unwrap(),
            NoiseSuppressionLevel::Off
        );
        assert_eq!(
            serde_json::from_str::<NoiseSuppressionLevel>("\"Soft\"").unwrap(),
            NoiseSuppressionLevel::Soft
        );
        assert_eq!(
            serde_json::from_str::<NoiseSuppressionLevel>("\"Max\"").unwrap(),
            NoiseSuppressionLevel::Max
        );
    }

    #[test]
    fn test_step31_advanced_notif_and_transcription_roundtrip() {
        let s = MirageSettings::default();
        assert!(s.advanced.notifications_enabled);
        assert!(s.advanced.notification_sound_enabled);
        assert_eq!(s.advanced.notification_sound_volume, 80);
        assert!(s.advanced.custom_notification_sound.is_none());

        let resp = ipc::TranscribeAudioResponse {
            transcription_id: 777123,
            text: "Привет, это тест".to_string(),
            pending: false,
            trial_remains_num: Some(2),
            trial_remains_until_date: None,
        };
        let r_json = serde_json::to_string(&resp).unwrap();
        let r_restored: ipc::TranscribeAudioResponse = serde_json::from_str(&r_json).unwrap();
        assert_eq!(resp, r_restored);

        let ev = ipc::DaemonPushEvent::VoiceTranscriptionUpdated {
            chat_id: 42,
            message_id: 100,
            transcription_id: 777123,
            text: "Привет".to_string(),
            pending: true,
        };
        let e_json = serde_json::to_string(&ev).unwrap();
        let e_restored: ipc::DaemonPushEvent = serde_json::from_str(&e_json).unwrap();
        assert_eq!(ev, e_restored);
    }

    #[test]
    fn test_step33_notification_policy_and_settings_roundtrip() {
        use crate::models::{ChatRecord, ChatType};
        use crate::settings::AdvancedConfig;

        // Backwards-compatible deserialization when new fields are omitted
        let legacy_json = r#"{"notifications_enabled":true,"notification_sound_volume":75}"#;
        let parsed: AdvancedConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.normalized_notification_mode(), "default");
        assert!(parsed.notification_whitelist_ids.is_empty());
        assert!(parsed.notification_muted_ids.is_empty());
        assert!(!parsed.mute_new_private_chats);
        assert!(!parsed.mute_new_groups);
        assert!(!parsed.mute_new_channels);

        let me = 555_123_i64;
        let friend = ChatRecord {
            chat_id: 1001,
            chat_type: ChatType::Private,
            title: "Friend".to_string(),
            is_muted: false,
            ..Default::default()
        };
        let muted_group = ChatRecord {
            chat_id: -100999,
            chat_type: ChatType::Supergroup,
            title: "Group".to_string(),
            is_muted: true,
            ..Default::default()
        };
        let saved = ChatRecord {
            chat_id: me,
            chat_type: ChatType::Private,
            title: "Избранное".to_string(),
            is_muted: false,
            ..Default::default()
        };

        let mut adv = AdvancedConfig::default();
        // Saved Messages (by chat_id or sender_id, even if is_outgoing=false) never notify
        assert!(!adv.should_notify_message(me, Some(&saved), Some(me), false, Some(me)));
        assert!(!adv.should_notify_message(me, Some(&saved), Some(me), false, None));
        assert!(!adv.should_notify_message(9999, None, Some(me), false, Some(me)));
        // Outgoing never notifies
        assert!(!adv.should_notify_message(1001, Some(&friend), Some(me), true, Some(1001)));

        // Default mode respects chat.is_muted, muted_ids, whitelist_ids, and unseen chat rules
        assert!(adv.should_notify_message(1001, Some(&friend), Some(me), false, Some(1001)));
        assert!(!adv.should_notify_message(-100999, Some(&muted_group), Some(me), false, Some(42)));

        adv.notification_muted_ids = vec![1001];
        assert!(!adv.should_notify_message(1001, Some(&friend), Some(me), false, Some(1001)));

        adv.notification_whitelist_ids = vec![-100999];
        assert!(adv.should_notify_message(-100999, Some(&muted_group), Some(me), false, Some(42)));

        // Whitelist mode allows ONLY whitelist IDs (overriding chat.is_muted) and silences others
        adv.notification_mode = "whitelist".to_string();
        assert!(adv.should_notify_message(-100999, Some(&muted_group), Some(me), false, Some(42)));
        assert!(!adv.should_notify_message(1001, Some(&friend), Some(me), false, Some(1001)));
        // Saved messages remain silent even if somehow in whitelist
        adv.notification_whitelist_ids.push(me);
        assert!(!adv.should_notify_message(me, Some(&saved), Some(me), false, Some(me)));

        // mute_all silences everyone
        adv.notification_mode = "mute_all".to_string();
        assert!(!adv.should_notify_message(-100999, Some(&muted_group), Some(me), false, Some(42)));
        assert!(!adv.should_notify_message(1001, Some(&friend), Some(me), false, Some(1001)));

        // New chat auto-mute rules
        adv.notification_mode = "default".to_string();
        adv.notification_whitelist_ids.clear();
        adv.notification_muted_ids.clear();
        adv.mute_new_private_chats = true;
        adv.mute_new_groups = true;
        adv.mute_new_channels = false;
        assert!(adv.should_mute_new_chat(ChatType::Private));
        assert!(adv.should_mute_new_chat(ChatType::Group));
        assert!(adv.should_mute_new_chat(ChatType::Supergroup));
        assert!(!adv.should_mute_new_chat(ChatType::Channel));
        assert!(!adv.should_notify_message(7777, None, Some(me), false, Some(7777)));
    }

    #[test]
    fn test_step35_ghost_mode_defaults_off_and_ringtone_defaults() {
        let s = MirageSettings::default();
        assert!(!s.ghost.hide_read_receipts);
        assert!(!s.ghost.hide_online_status);
        assert!(!s.ghost.hide_typing);
        assert!(!s.ghost.hide_story_views);
        assert!(s.ghost.save_deleted_messages);
        assert!(s.ghost.save_edit_history);
        assert!(s.ghost.auto_save_ttl_media);

        assert!(s.advanced.call_ringtone_enabled);
        assert_eq!(s.advanced.call_ringtone_volume, 80);
        assert!(s.advanced.custom_call_ringtone.is_none());
        assert!(s.advanced.custom_call_ringtone_name.is_none());
    }

    #[test]
    fn test_step35_waveform_5bit_encode_decode_roundtrip() {
        let pcm: Vec<i16> = (0..4800)
            .map(|i| {
                let amp = if i < 1600 { 2000 } else if i < 3200 { 18000 } else { 9000 };
                if i % 2 == 0 { amp } else { -amp }
            })
            .collect();
        let bars = compute_waveform_from_pcm16(&pcm, 63);
        assert_eq!(bars.len(), 63);
        assert!(bars.iter().all(|&b| b <= 31));
        let packed = encode_waveform_5bit(&bars);
        assert_eq!(packed.len(), (63 * 5usize).div_ceil(8));
        let decoded = decode_waveform_5bit(&packed);
        assert_eq!(&decoded[..63], bars.as_slice());
    }
}
