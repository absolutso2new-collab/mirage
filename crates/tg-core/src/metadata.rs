use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Estimated Telegram account metadata based on ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountMetadata {
    pub chat_id: i64,
    pub estimated_created: String,
    pub is_exact: bool,
}

/// Estimates the approximate year / era of Telegram account registration based on user ID.
/// Telegram user IDs are sequentially assigned 64-bit integers.
pub fn estimate_account_creation(user_id: i64) -> AccountMetadata {
    if user_id <= 0 {
        return AccountMetadata {
            chat_id: user_id,
            estimated_created: "Channel / Group".to_string(),
            is_exact: false,
        };
    }

    let estimated = match user_id {
        0..=50_000_000 => "Late 2013 / Early 2014",
        50_000_001..=100_000_000 => "2014",
        100_000_001..=200_000_000 => "2015",
        200_000_001..=350_000_000 => "2016",
        350_000_001..=500_000_000 => "2017",
        500_000_001..=750_000_000 => "2018",
        750_000_001..=1_050_000_000 => "2019",
        1_050_000_001..=1_500_000_000 => "2020",
        1_500_000_001..=2_150_000_000 => "2021",
        2_150_000_001..=5_500_000_000 => "2022 - 2023",
        5_500_000_001..=6_500_000_000 => "2023",
        6_500_000_001..=7_500_000_000 => "2024",
        7_500_000_001..=8_500_000_000 => "2025",
        _ => "2026+",
    };

    AccountMetadata {
        chat_id: user_id,
        estimated_created: estimated.to_string(),
        is_exact: false,
    }
}

/// Checks whether a unicode character is a combining diacritical mark.
fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}' // Combining Diacritical Marks
        | '\u{0483}'..='\u{0489}' // Cyrillic combining signs
        | '\u{1AB0}'..='\u{1AFF}' // Combining Diacritical Marks Extended
        | '\u{1DC0}'..='\u{1DFF}' // Combining Diacritical Marks Supplement
        | '\u{20D0}'..='\u{20FF}' // Combining Diacritical Marks for Symbols
        | '\u{FE20}'..='\u{FE2F}' // Combining Half Marks
    )
}

/// Strips excessive Zalgo combining characters, allowing at most 1 combining mark per base character.
/// This preserves legitimate Cyrillic accents (e.g. й/ё decomposed) while stripping zalgo corruption.
pub fn strip_zalgo(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut combining_count = 0usize;

    for c in input.chars() {
        if is_combining_mark(c) {
            if combining_count < 1 {
                out.push(c);
                combining_count += 1;
            }
            // else skip excessive combining character
        } else {
            out.push(c);
            combining_count = 0;
        }
    }

    out
}

/// Constant-time byte slice equality to avoid timing side-channels on tokens and digests.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

const PASSCODE_KDF_ROUNDS: u32 = 100_000;
const PASSCODE_V2_PREFIX: &str = "v2$";

fn hash_passcode_v1(passcode: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(passcode.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Computes hardened iterated SHA-256 key-stretched hash (`v2$<hex>`) of `salt:passcode`.
pub fn hash_passcode(passcode: &str, salt: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"mirage-passcode-v2:");
    hasher.update(salt.as_bytes());
    hasher.update(b":");
    hasher.update(passcode.as_bytes());
    let mut digest: [u8; 32] = hasher.finalize().into();

    for round in 1..PASSCODE_KDF_ROUNDS {
        let mut round_hasher = Sha256::new();
        round_hasher.update(digest);
        round_hasher.update(salt.as_bytes());
        round_hasher.update(round.to_le_bytes());
        digest = round_hasher.finalize().into();
    }

    let mut hex_out = String::with_capacity(PASSCODE_V2_PREFIX.len() + 64);
    hex_out.push_str(PASSCODE_V2_PREFIX);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex_out, "{b:02x}");
    }
    hex_out
}

/// Returns `true` if `expected_hash` uses legacy single-round SHA-256 and should be upgraded.
pub fn needs_passcode_rehash(expected_hash: &str) -> bool {
    !expected_hash.starts_with(PASSCODE_V2_PREFIX)
}

/// Verifies whether `passcode` matches `expected_hash` (`v2$` or legacy v1) with `salt`.
pub fn verify_passcode(passcode: &str, salt: &str, expected_hash: &str) -> bool {
    if expected_hash.starts_with(PASSCODE_V2_PREFIX) {
        let computed = hash_passcode(passcode, salt);
        constant_time_eq(computed.as_bytes(), expected_hash.as_bytes())
    } else {
        let computed = hash_passcode_v1(passcode, salt);
        constant_time_eq(computed.as_bytes(), expected_hash.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step38_passcode_v2_and_legacy_migration() {
        let salt = "salt-123";
        let code = "4242";
        let v2 = hash_passcode(code, salt);
        assert!(v2.starts_with("v2$"));
        assert!(!needs_passcode_rehash(&v2));
        assert!(verify_passcode(code, salt, &v2));
        assert!(!verify_passcode("0000", salt, &v2));

        let legacy = hash_passcode_v1(code, salt);
        assert!(needs_passcode_rehash(&legacy));
        assert!(verify_passcode(code, salt, &legacy));
    }
}
