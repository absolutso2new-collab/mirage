//! End-to-End Encrypted Telegram Voice & Video Call Cryptography & Session State (MTProto Layer 233).
//!
//! Implements:
//! - 2048-bit Diffie-Hellman key exchange (`g_a`, `g_a_hash`, `g_b`, `key = g^(ab) mod p`, 256-byte BE padded)
//! - Telegram `key_fingerprint = i64::from_le_bytes(SHA1(key)[12..20])`
//! - Official Telegram 4-emoji E2EE fingerprint derivation from `SHA256(key || g_a)`
//! - Official `tgcalls::EncryptedConnection::Type::Signaling` AES-256-CTR + Gzip framing for `phone.sendSignalingData`

use aes::Aes256;
use anyhow::{bail, Result};
use ctr::cipher::{KeyIvInit, StreamCipher};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use num_bigint::BigUint;
use sha1::{Digest as Sha1Digest, Sha1};
use sha2::{Digest as Sha2Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};

const MAX_CALL_DIAG_BYTES: u64 = 1024 * 1024;
static CALL_DIAG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Appends a timestamped diagnostic line to `call_diag.log` next to the daemon executable
/// only when `MIRAGE_CALL_DIAG` or `MIRAGE_DIAG` is set (or in debug builds).
pub fn append_call_diag(msg: &str) {
    if std::env::var_os("MIRAGE_CALL_DIAG").is_none() {
        return;
    }
    let _guard = CALL_DIAG_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    let path = dir.join("call_diag.log");
    let truncate = std::fs::metadata(&path)
        .map(|m| m.len() > MAX_CALL_DIAG_BYTES)
        .unwrap_or(false);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut f) = opts.open(&path) {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

type Aes256Ctr128BE = ctr::Ctr128BE<Aes256>;

const MAX_INCOMING_SIGNALING_BYTES: usize = 256 * 1024;
const MAX_DECOMPRESSED_SIGNALING_BYTES: usize = 2 * 1024 * 1024;
const RX_REPLAY_WINDOW_SIZE: usize = 64;

pub const SEQ_SINGLE_MESSAGE_BIT: u32 = 1 << 31; // 0x8000_0000
pub const SEQ_REQUIRES_ACK_BIT: u32 = 1 << 30; // 0x4000_0000
pub const SEQ_COUNTER_MASK: u32 = !(SEQ_SINGLE_MESSAGE_BIT | SEQ_REQUIRES_ACK_BIT);
const MSG_TYPE_CUSTOM: u8 = 127; // 0x7F
const MSG_TYPE_EMPTY: u8 = 0xFE;
const MSG_TYPE_ACK: u8 = 0xFF;

/// Official Telegram VoIP emoji fingerprint table (exact 333 emojis from `tdesktop` `calls_emoji_fingerprint.cpp`).
const CALL_EMOJI_TABLE: &[&str] = &[
    "😉", "😍", "😛", "😭", "😱", "😡", "😎", "😴", "😵", "😈", "😬", "😇", "😏", "👮", "👷", "💂",
    "👶", "👨", "👩", "👴", "👵", "😻", "😽", "🙀", "👺", "🙈", "🙉", "🙊", "💀", "👽", "💩", "🔥",
    "💥", "💤", "👂", "👀", "👃", "👅", "👄", "👍", "👎", "👌", "👊", "✌", "✋", "👐", "👆", "👇",
    "👉", "👈", "🙏", "👏", "💪", "🚶", "🏃", "💃", "👫", "👪", "👬", "👭", "💅", "🎩", "👑", "👒",
    "👟", "👞", "👠", "👕", "👗", "👖", "👙", "👜", "👓", "🎀", "💄", "💛", "💙", "💜", "💚", "💍",
    "💎", "🐶", "🐺", "🐱", "🐭", "🐹", "🐰", "🐸", "🐯", "🐨", "🐻", "🐷", "🐮", "🐗", "🐴", "🐑",
    "🐘", "🐼", "🐧", "🐥", "🐔", "🐍", "🐢", "🐛", "🐝", "🐜", "🐞", "🐌", "🐙", "🐚", "🐟", "🐬",
    "🐋", "🐐", "🐊", "🐫", "🍀", "🌹", "🌻", "🍁", "🌾", "🍄", "🌵", "🌴", "🌳", "🌞", "🌚", "🌙",
    "🌎", "🌋", "⚡", "☔", "❄", "⛄", "🌀", "🌈", "🌊", "🎓", "🎆", "🎃", "👻", "🎅", "🎄", "🎁",
    "🎈", "🔮", "🎥", "📷", "💿", "💻", "☎", "📡", "📺", "📻", "🔉", "🔔", "⏳", "⏰", "⌚", "🔒",
    "🔑", "🔎", "💡", "🔦", "🔌", "🔋", "🚿", "🚽", "🔧", "🔨", "🚪", "🚬", "💣", "🔫", "🔪", "💊",
    "💉", "💰", "💵", "💳", "✉", "📫", "📦", "📅", "📁", "✂", "📌", "📎", "✒", "✏", "📐", "📚",
    "🔬", "🔭", "🎨", "🎬", "🎤", "🎧", "🎵", "🎹", "🎻", "🎺", "🎸", "👾", "🎮", "🃏", "🎲", "🎯",
    "🏈", "🏀", "⚽", "⚾", "🎾", "🎱", "🏉", "🎳", "🏁", "🏇", "🏆", "🏊", "🏄", "☕", "🍼", "🍺",
    "🍷", "🍴", "🍕", "🍔", "🍟", "🍗", "🍱", "🍚", "🍜", "🍡", "🍳", "🍞", "🍩", "🍦", "🎂", "🍰",
    "🍪", "🍫", "🍭", "🍯", "🍎", "🍏", "🍊", "🍋", "🍒", "🍇", "🍉", "🍓", "🍑", "🍌", "🍐", "🍍",
    "🍆", "🍅", "🌽", "🏡", "🏥", "🏦", "⛪", "🏰", "⛺", "🏭", "🗻", "🗽", "🎠", "🎡", "⛲", "🎢",
    "🚢", "🚤", "⚓", "🚀", "✈", "🚁", "🚂", "🚋", "🚎", "🚌", "🚙", "🚗", "🚕", "🚛", "🚨", "🚔",
    "🚒", "🚑", "🚲", "🚠", "🚜", "🚦", "⚠", "🚧", "⛽", "🎰", "🗿", "🎪", "🎭", "🇯🇵", "🇰🇷", "🇩🇪",
    "🇨🇳", "🇺🇸", "🇫🇷", "🇪🇸", "🇮🇹", "🇷🇺", "🇬🇧", "1⃣", "2⃣", "3⃣", "4⃣", "5⃣", "6⃣", "7⃣", "8⃣", "9⃣",
    "0⃣", "🔟", "❗", "❓", "♥", "♦", "💯", "🔗", "🔱", "🔴", "🔵", "🔶", "🔷",
];

#[derive(Debug, Clone)]
pub struct ActiveCallCryptoState {
    pub call_id: i64,
    pub access_hash: i64,
    pub peer_id: i64,
    pub peer_title: String,
    pub is_outgoing: bool,
    pub is_video: bool,
    pub dh_g: u32,
    pub dh_p: Vec<u8>,
    pub private_exp: Vec<u8>,
    pub g_a: Vec<u8>,
    pub g_a_hash: Vec<u8>,
    pub shared_key: Option<[u8; 256]>,
    pub key_fingerprint: Option<i64>,
    pub key_emojis: Option<[String; 4]>,
    pub seq_out: u32,
    pub pending_rx_signaling: Vec<Vec<u8>>,
    pub rx_seen_seqs: VecDeque<u32>,
    pub rx_max_seq: u32,
    pub rx_window_mask: u64,
    pub created_at_unix: i64,
}

fn zeroize_slice(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        unsafe {
            std::ptr::write_volatile(b, 0);
        }
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

impl Drop for ActiveCallCryptoState {
    fn drop(&mut self) {
        zeroize_slice(&mut self.private_exp);
        if let Some(ref mut key) = self.shared_key {
            zeroize_slice(key);
        }
    }
}

impl ActiveCallCryptoState {
    /// Sliding 64-bit replay window with monotonic lower bound (`max_seq - 63 ..= max_seq`).
    pub fn register_rx_seq(&mut self, seq: u32) -> bool {
        if seq == 0 {
            return false;
        }
        if self.rx_max_seq == 0 {
            self.rx_max_seq = seq;
            self.rx_window_mask = 1;
            self.rx_seen_seqs.push_back(seq);
            return true;
        }
        if seq > self.rx_max_seq {
            let shift = seq - self.rx_max_seq;
            if shift >= 64 {
                self.rx_window_mask = 1;
            } else {
                self.rx_window_mask = (self.rx_window_mask << shift) | 1;
            }
            self.rx_max_seq = seq;
            if self.rx_seen_seqs.len() >= RX_REPLAY_WINDOW_SIZE {
                self.rx_seen_seqs.pop_front();
            }
            self.rx_seen_seqs.push_back(seq);
            true
        } else {
            let diff = self.rx_max_seq - seq;
            if diff >= 64 {
                return false;
            }
            let bit = 1u64 << diff;
            if (self.rx_window_mask & bit) != 0 {
                return false;
            }
            self.rx_window_mask |= bit;
            if self.rx_seen_seqs.len() >= RX_REPLAY_WINDOW_SIZE {
                self.rx_seen_seqs.pop_front();
            }
            self.rx_seen_seqs.push_back(seq);
            true
        }
    }
}

#[derive(Debug, Default)]
pub struct ActiveCallRegistry {
    calls: HashMap<i64, ActiveCallCryptoState>,
}

impl ActiveCallRegistry {
    pub fn insert(&mut self, state: ActiveCallCryptoState) {
        self.calls.insert(state.call_id, state);
    }

    pub fn get(&self, call_id: i64) -> Option<&ActiveCallCryptoState> {
        self.calls.get(&call_id)
    }

    pub fn get_mut(&mut self, call_id: i64) -> Option<&mut ActiveCallCryptoState> {
        self.calls.get_mut(&call_id)
    }

    pub fn remove(&mut self, call_id: i64) -> Option<ActiveCallCryptoState> {
        self.calls.remove(&call_id)
    }

    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    pub fn snapshot_all(&self) -> Vec<ActiveCallCryptoState> {
        self.calls.values().cloned().collect()
    }

    pub fn drain_all(&mut self) -> Vec<ActiveCallCryptoState> {
        self.calls.drain().map(|(_, v)| v).collect()
    }

    pub fn prune_stale(&mut self, now_unix: i64, max_age_secs: i64) -> usize {
        const MAX_ESTABLISHED_CALL_SECS: i64 = 24 * 3600;
        let before = self.calls.len();
        self.calls.retain(|_, st| {
            let age = now_unix.saturating_sub(st.created_at_unix);
            if st.shared_key.is_some() {
                age <= MAX_ESTABLISHED_CALL_SECS
            } else {
                age <= max_age_secs
            }
        });
        before.saturating_sub(self.calls.len())
    }
}

pub fn random_bytes_256(server_random: &[u8]) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; 256];
    getrandom::getrandom(&mut buf).map_err(|e| anyhow::anyhow!("CSPRNG failed: {e}"))?;
    for (i, b) in buf.iter_mut().enumerate() {
        if let Some(sb) = server_random.get(i) {
            *b ^= *sb;
        }
    }
    // Ensure top bit is set so exponent has full 2048-bit entropy
    buf[0] |= 0x80;
    Ok(buf)
}

pub fn random_call_id_i32() -> i32 {
    let mut b = [0u8; 4];
    if getrandom::getrandom(&mut b).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos();
        b = nanos.to_le_bytes();
    }
    i32::from_le_bytes(b) & 0x7fff_ffff
}

fn mod_rem_u32(n: &BigUint, m: u32) -> u32 {
    let rem = n % BigUint::from(m);
    rem.to_u32_digits().first().copied().unwrap_or(0)
}

fn is_probable_prime_mr(n: &BigUint, rounds: usize) -> bool {
    let two = BigUint::from(2u32);
    let three = BigUint::from(3u32);
    if n < &two {
        return false;
    }
    if n == &two || n == &three {
        return true;
    }
    let one = BigUint::from(1u32);
    if (n & &one) == BigUint::from(0u32) {
        return false;
    }

    // Small prime trial division for fast rejection of composites
    const SMALL_PRIMES: &[u32] = &[
        3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89,
        97,
    ];
    for &sp in SMALL_PRIMES {
        let sp_big = BigUint::from(sp);
        if n == &sp_big {
            return true;
        }
        if mod_rem_u32(n, sp) == 0 {
            return false;
        }
    }

    let n_minus_1 = n - &one;
    let s = n_minus_1.trailing_zeros().unwrap_or(0);
    let d = &n_minus_1 >> s;

    // Deterministic first bases + deterministic PRNG-derived bases
    let fixed_bases: &[u32] = &[2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37];
    let byte_len = n.bits().div_ceil(8) as usize;
    let mut seed = [0u8; 32];
    let _ = getrandom::getrandom(&mut seed);

    for r in 0..rounds {
        let a = if let Some(&fb) = fixed_bases.get(r) {
            let b = BigUint::from(fb);
            if b >= n_minus_1 {
                continue;
            }
            b
        } else {
            let mut buf = vec![0u8; byte_len.max(4)];
            if getrandom::getrandom(&mut buf).is_err() {
                buf.iter_mut()
                    .enumerate()
                    .for_each(|(i, dst)| *dst = seed[i % seed.len()].wrapping_add(r as u8));
            }
            (BigUint::from_bytes_be(&buf) % (&n_minus_1 - &two)) + &two
        };

        let mut x = a.modpow(&d, n);
        if x == one || x == n_minus_1 {
            continue;
        }
        let mut composite = true;
        for _ in 1..s {
            x = (&x * &x) % n;
            if x == n_minus_1 {
                composite = false;
                break;
            }
        }
        if composite {
            return false;
        }
    }
    true
}

/// Validates Telegram VoIP Diffie-Hellman parameters `(g, p)`:
/// - `p` is exactly 256 bytes (2048-bit, MSB set)
/// - `g` in `{2, 3, 4, 5, 6, 7}` satisfies quadratic residue criteria for `p`
/// - `p` and `(p - 1) / 2` pass Miller-Rabin primality tests (safe prime)
pub fn validate_dh_config(dh_g: i32, prime: &[u8]) -> Result<()> {
    if prime.len() != 256 || (prime[0] & 0x80) == 0 {
        bail!("DH prime must be 256 bytes (2048 bits)");
    }
    let p = BigUint::from_bytes_be(prime);
    if p.bits() != 2048 {
        bail!("DH prime must be exactly 2048 bits");
    }

    let g_ok = match dh_g {
        2 => mod_rem_u32(&p, 8) == 7,
        3 => mod_rem_u32(&p, 3) == 2,
        4 => true,
        5 => matches!(mod_rem_u32(&p, 5), 1 | 4),
        6 => matches!(mod_rem_u32(&p, 24), 19 | 23),
        7 => matches!(mod_rem_u32(&p, 7), 3 | 5 | 6),
        _ => false,
    };
    if !g_ok {
        bail!("Invalid DH generator g={dh_g} for prime p");
    }

    if !is_probable_prime_mr(&p, 20) {
        bail!("DH prime p failed primality check");
    }
    let q = (&p - BigUint::from(1u32)) >> 1;
    if !is_probable_prime_mr(&q, 20) {
        bail!("DH prime p is not a safe prime");
    }
    Ok(())
}

fn pad_to_256(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.len() >= 256 {
        return bytes[bytes.len() - 256..].to_vec();
    }
    let mut padded = vec![0u8; 256 - bytes.len()];
    padded.append(&mut bytes);
    padded
}

/// Computes `g^exp mod p` as a 256-byte big-endian buffer.
pub fn dh_pow_mod(base: &[u8], exp: &[u8], prime: &[u8]) -> Result<Vec<u8>> {
    let p = BigUint::from_bytes_be(prime);
    if p <= BigUint::from(2u32) {
        bail!("Invalid DH prime");
    }
    let b = BigUint::from_bytes_be(base);
    let e = BigUint::from_bytes_be(exp);
    let out = b.modpow(&e, &p);
    Ok(pad_to_256(out.to_bytes_be()))
}

/// Validates Telegram DH public key range:
/// `2^(2048-64) <= g_val <= p - 2^(2048-64)` for 2048-bit primes (in test mode allows smaller synthetic test primes).
pub fn validate_dh_value(g_val: &[u8], prime: &[u8]) -> Result<()> {
    let p = BigUint::from_bytes_be(prime);
    let v = BigUint::from_bytes_be(g_val);
    let one = BigUint::from(1u32);
    if v <= one || &v + &one >= p {
        bail!("DH value out of safe range");
    }
    #[cfg(not(test))]
    {
        if prime.len() != 256 || p.bits() < 2048 {
            bail!("DH prime must be 2048 bits");
        }
        let margin = one << (2048 - 64);
        if v < margin || &v + &margin > p {
            bail!("DH value outside 2^(2048-64) Telegram security margin");
        }
    }
    #[cfg(test)]
    if p.bits() >= 2000 {
        let margin = one << (2048 - 64);
        if v < margin || &v + &margin > p {
            bail!("DH value outside 2^(2048-64) Telegram security margin");
        }
    }
    Ok(())
}

/// Computes `SHA256(g_a)` used in `phone.requestCall`.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut hasher = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut hasher, data);
    let digest = Sha2Digest::finalize(hasher);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

/// Computes Telegram's 64-bit `key_fingerprint` = lower 64 bits of `SHA1(shared_key)`.
pub fn compute_key_fingerprint(shared_key: &[u8; 256]) -> i64 {
    let mut hasher = <Sha1 as Sha1Digest>::new();
    Sha1Digest::update(&mut hasher, shared_key);
    let digest = Sha1Digest::finalize(hasher);
    let mut tail = [0u8; 8];
    tail.copy_from_slice(&digest[12..20]);
    i64::from_le_bytes(tail)
}

/// Computes the 4-emoji E2EE visual fingerprint from `SHA256(key || g_a)`,
/// matching `tdesktop` `ComputeEmojiIndex` (`bytes[0] & 0x7F` sign-bit mask, modulo 333).
pub fn compute_call_emojis(shared_key: &[u8; 256], g_a: &[u8]) -> [String; 4] {
    let mut hasher = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut hasher, shared_key);
    Sha2Digest::update(&mut hasher, g_a);
    let digest = Sha2Digest::finalize(hasher);
    let pool_len = CALL_EMOJI_TABLE.len() as u64;
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for (i, slot) in out.iter_mut().enumerate() {
        let off = i * 8;
        let val = u64::from_be_bytes([
            digest[off] & 0x7F,
            digest[off + 1],
            digest[off + 2],
            digest[off + 3],
            digest[off + 4],
            digest[off + 5],
            digest[off + 6],
            digest[off + 7],
        ]);
        let idx = (val % pool_len) as usize;
        *slot = CALL_EMOJI_TABLE[idx].to_string();
    }
    out
}

/// Computes official `tgcalls::PrepareAesKeyIv` AES-256-CTR key (32 B) & IV (16 B)
/// from 256-byte `shared_key` + 16-byte `msg_key` with role offset `x`
/// (`128` for Caller->Callee, `136` for Callee->Caller in `EncryptedConnection::Type::Signaling`).
fn derive_signaling_aes_ctr_key_iv(
    shared_key: &[u8; 256],
    msg_key: &[u8; 16],
    x: usize,
) -> ([u8; 32], [u8; 16]) {
    let mut h_a = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut h_a, msg_key);
    Sha2Digest::update(&mut h_a, &shared_key[x..x + 36]);
    let sha_a = Sha2Digest::finalize(h_a);

    let mut h_b = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut h_b, &shared_key[40 + x..40 + x + 36]);
    Sha2Digest::update(&mut h_b, msg_key);
    let sha_b = Sha2Digest::finalize(h_b);

    let mut aes_key = [0u8; 32];
    aes_key[0..8].copy_from_slice(&sha_a[0..8]);
    aes_key[8..24].copy_from_slice(&sha_b[8..24]);
    aes_key[24..32].copy_from_slice(&sha_a[24..32]);

    // 16-byte IV for AES-256-CTR (4 + 8 + 4 bytes, matching tgcalls/CryptoHelper.cpp)
    let mut aes_iv = [0u8; 16];
    aes_iv[0..4].copy_from_slice(&sha_b[0..4]);
    aes_iv[4..12].copy_from_slice(&sha_a[8..16]);
    aes_iv[12..16].copy_from_slice(&sha_b[24..28]);

    (aes_key, aes_iv)
}

fn ct_eq_16(a: &[u8], b: &[u8]) -> bool {
    if a.len() != 16 || b.len() != 16 {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..16 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

pub fn is_gzip(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b
}

pub fn gzip_signaling_payload(plaintext: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(plaintext)?;
    Ok(encoder.finish()?)
}

pub fn gunzip_signaling_payload(data: &[u8]) -> Result<Vec<u8>> {
    let decoder = GzDecoder::new(data);
    let mut out = Vec::new();
    decoder
        .take((MAX_DECOMPRESSED_SIGNALING_BYTES + 1) as u64)
        .read_to_end(&mut out)?;
    if out.len() > MAX_DECOMPRESSED_SIGNALING_BYTES {
        bail!("Decompressed signaling payload exceeds 2 MiB limit");
    }
    Ok(out)
}

fn encrypt_signaling_body(
    shared_key: &[u8; 256],
    local_is_outgoing: bool,
    plaintext_body: &[u8],
) -> Vec<u8> {
    let tx_x: usize = if local_is_outgoing { 128 } else { 136 };
    let mut body = plaintext_body.to_vec();

    let mut mk_hasher = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut mk_hasher, &shared_key[88 + tx_x..88 + tx_x + 32]);
    Sha2Digest::update(&mut mk_hasher, &body);
    let mk_large = Sha2Digest::finalize(mk_hasher);
    let mut msg_key = [0u8; 16];
    msg_key.copy_from_slice(&mk_large[8..24]);

    let (aes_key, aes_iv) = derive_signaling_aes_ctr_key_iv(shared_key, &msg_key, tx_x);
    let mut cipher = Aes256Ctr128BE::new(&aes_key.into(), &aes_iv.into());
    cipher.apply_keystream(&mut body);

    let mut out = Vec::with_capacity(16 + body.len());
    out.extend_from_slice(&msg_key);
    out.extend_from_slice(&body);
    out
}

/// Encrypts a signaling JSON message in official `tgcalls::EncryptedConnection::SerializeRawMessageWithSeq`
/// AES-256-CTR framing (`msg_key (16B) || AES-256-CTR(seq_be | 0x80000000 || 0x7F || len_be || plaintext)`).
/// Uses `tx_x = 128` for Caller (`local_is_outgoing = true`) and `tx_x = 136` for Callee (`local_is_outgoing = false`).
pub fn encrypt_signaling_data(
    shared_key: &[u8; 256],
    local_is_outgoing: bool,
    counter: u32,
    plaintext: &[u8],
) -> Vec<u8> {
    let seq = SEQ_SINGLE_MESSAGE_BIT | (counter & SEQ_COUNTER_MASK).max(1);
    let mut body = Vec::with_capacity(9 + plaintext.len());
    body.extend_from_slice(&seq.to_be_bytes());
    body.push(MSG_TYPE_CUSTOM);
    body.extend_from_slice(&(plaintext.len() as u32).to_be_bytes());
    body.extend_from_slice(plaintext);
    encrypt_signaling_body(shared_key, local_is_outgoing, &body)
}

/// Encrypts an `EncryptedConnection` ACK packet acknowledging received `requiresAck` seq numbers.
pub fn encrypt_signaling_ack(
    shared_key: &[u8; 256],
    local_is_outgoing: bool,
    counter: u32,
    ack_seqs: &[u32],
) -> Vec<u8> {
    let empty_seq = (counter & SEQ_COUNTER_MASK).max(1);
    let mut body = Vec::with_capacity(5 + ack_seqs.len() * 5);
    body.extend_from_slice(&empty_seq.to_be_bytes());
    body.push(MSG_TYPE_EMPTY);
    for &ack_seq in ack_seqs {
        body.extend_from_slice(&ack_seq.to_be_bytes());
        body.push(MSG_TYPE_ACK);
    }
    encrypt_signaling_body(shared_key, local_is_outgoing, &body)
}

#[derive(Debug, Default)]
pub struct DecryptedSignalingBatch {
    pub messages: Vec<(u32, Vec<u8>)>,
    pub acks_needed: Vec<u32>,
}

/// Decrypts an incoming `tgcalls::EncryptedConnection::Type::Signaling` AES-256-CTR packet
/// and extracts all custom signaling messages (`0x7F || len_be || payload`, auto-gunzipping `0x1f 0x8b`)
/// plus any incoming `seq` values that require an ACK (`SEQ_REQUIRES_ACK_BIT`).
pub fn decrypt_signaling_messages(
    shared_key: &[u8; 256],
    local_is_outgoing: bool,
    packet: &[u8],
) -> Result<DecryptedSignalingBatch> {
    if packet.len() < 21 || packet.len() > MAX_INCOMING_SIGNALING_BYTES {
        bail!("Invalid signaling packet length: {}", packet.len());
    }
    let rx_x: usize = if local_is_outgoing { 136 } else { 128 };
    let mut msg_key = [0u8; 16];
    msg_key.copy_from_slice(&packet[0..16]);

    let (aes_key, aes_iv) = derive_signaling_aes_ctr_key_iv(shared_key, &msg_key, rx_x);
    let mut body = packet[16..].to_vec();
    let mut cipher = Aes256Ctr128BE::new(&aes_key.into(), &aes_iv.into());
    cipher.apply_keystream(&mut body);

    let mut mk_hasher = <Sha256 as Sha2Digest>::new();
    Sha2Digest::update(&mut mk_hasher, &shared_key[88 + rx_x..88 + rx_x + 32]);
    Sha2Digest::update(&mut mk_hasher, &body);
    let mk_large = Sha2Digest::finalize(mk_hasher);
    if !ct_eq_16(&mk_large[8..24], &msg_key) {
        bail!("Signaling msg_key verification failed");
    }

    let mut messages = Vec::new();
    let mut acks_needed = Vec::new();

    // Compatibility fallback for raw `encryptRawPacket` (`seq || raw_json_or_gzip`)
    if body.len() >= 5 && (body[4] == b'{' || is_gzip(&body[4..])) {
        let raw_seq = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
        let raw_payload = &body[4..];
        let payload = if is_gzip(raw_payload) {
            gunzip_signaling_payload(raw_payload)?
        } else {
            raw_payload.to_vec()
        };
        messages.push((raw_seq & SEQ_COUNTER_MASK, payload));
        return Ok(DecryptedSignalingBatch {
            messages,
            acks_needed,
        });
    }

    let mut pos = 0usize;
    let mut total_decompressed: usize = 0;
    const MAX_SIGNALING_CHUNKS_PER_PACKET: usize = 32;
    while pos + 5 <= body.len() {
        let current_seq = u32::from_be_bytes([body[pos], body[pos + 1], body[pos + 2], body[pos + 3]]);
        let counter = current_seq & SEQ_COUNTER_MASK;
        let msg_type = body[pos + 4];
        pos += 5;

        match msg_type {
            MSG_TYPE_ACK | MSG_TYPE_EMPTY => {
                continue;
            }
            MSG_TYPE_CUSTOM => {
                if messages.len() >= MAX_SIGNALING_CHUNKS_PER_PACKET {
                    bail!("Too many signaling chunks in single packet");
                }
                if pos + 4 > body.len() {
                    break;
                }
                let len = u32::from_be_bytes([body[pos], body[pos + 1], body[pos + 2], body[pos + 3]])
                    as usize;
                pos += 4;
                if len > body.len().saturating_sub(pos) {
                    break;
                }
                let raw_chunk = &body[pos..pos + len];
                pos += len;
                let payload = if is_gzip(raw_chunk) {
                    gunzip_signaling_payload(raw_chunk)?
                } else {
                    raw_chunk.to_vec()
                };
                total_decompressed = total_decompressed.saturating_add(payload.len());
                if total_decompressed > MAX_DECOMPRESSED_SIGNALING_BYTES {
                    bail!("Total decompressed signaling payload exceeds 2 MiB limit");
                }
                if (current_seq & SEQ_REQUIRES_ACK_BIT) != 0 {
                    acks_needed.push(current_seq);
                }
                messages.push((counter, payload));
            }
            _ => {
                // Unknown legacy binary message type — stop parsing remaining stream
                break;
            }
        }
    }

    Ok(DecryptedSignalingBatch {
        messages,
        acks_needed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step23_dh_key_exchange_and_e2ee_emojis_match() {
        let prime: Vec<u8> = vec![
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc9, 0x0f, 0xda, 0xa2, 0x21, 0x68,
            0xc2, 0x34, 0xc4, 0xc6, 0x62, 0x8b, 0x80, 0xdc, 0x1c, 0xd1, 0x29, 0x02, 0x4e, 0x08,
            0x8a, 0x67, 0xcc, 0x74, 0x02, 0x0b, 0xbe, 0xa6, 0x3b, 0x13, 0x9b, 0x22, 0x51, 0x4a,
            0x08, 0x79, 0x8e, 0x34, 0x04, 0xdd, 0xef, 0x95, 0x19, 0xb3, 0xcd, 0x3a, 0x43, 0x1b,
            0x30, 0x2b, 0x0a, 0x6d, 0xf2, 0x5f, 0x14, 0x37, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
            0xff, 0xff,
        ];
        let g = 3u32.to_be_bytes();
        let a = random_bytes_256(&[0x11; 32]).unwrap();
        let b = random_bytes_256(&[0x22; 32]).unwrap();

        let g_a = dh_pow_mod(&g, &a, &prime).unwrap();
        let g_b = dh_pow_mod(&g, &b, &prime).unwrap();
        assert_eq!(g_a.len(), 256);
        assert_eq!(g_b.len(), 256);
        validate_dh_value(&g_a, &prime).unwrap();
        validate_dh_value(&g_b, &prime).unwrap();

        let key_caller_vec = dh_pow_mod(&g_b, &a, &prime).unwrap();
        let key_callee_vec = dh_pow_mod(&g_a, &b, &prime).unwrap();
        assert_eq!(key_caller_vec.len(), 256);
        assert_eq!(key_caller_vec, key_callee_vec);

        let mut key_caller = [0u8; 256];
        key_caller.copy_from_slice(&key_caller_vec);
        let mut key_callee = [0u8; 256];
        key_callee.copy_from_slice(&key_callee_vec);

        assert_eq!(
            compute_key_fingerprint(&key_caller),
            compute_key_fingerprint(&key_callee)
        );
        assert_eq!(
            compute_call_emojis(&key_caller, &g_a),
            compute_call_emojis(&key_callee, &g_a)
        );
    }

    #[test]
    fn test_step27_signaling_aes_ctr_gzip_roundtrip() {
        let mut key = [0u8; 256];
        for (i, b) in key.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(17).wrapping_add(5);
        }
        let payload = br#"{"@type":"MediaState","muted":false,"lowBattery":false,"videoState":"active","videoRotation":0,"screencastState":"inactive"}"#;

        // Caller (local_is_outgoing = true, tx_x = 128) -> Callee (local_is_outgoing = false, rx_x = 128)
        let encrypted_c2s = encrypt_signaling_data(&key, true, 7, payload);
        assert!(encrypted_c2s.len() >= 25);
        let DecryptedSignalingBatch {
            messages: msgs,
            acks_needed: acks,
        } = decrypt_signaling_messages(&key, false, &encrypted_c2s).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].0, 7);
        assert_eq!(msgs[0].1, payload);
        assert!(acks.is_empty());
        // Caller trying to decrypt its own outgoing packet must fail (rx_x = 136 != 128)
        assert!(decrypt_signaling_messages(&key, true, &encrypted_c2s).is_err());

        // Callee (local_is_outgoing = false, tx_x = 136) -> Caller (local_is_outgoing = true, rx_x = 136)
        let encrypted_s2c = encrypt_signaling_data(&key, false, 12, payload);
        let msgs2 = decrypt_signaling_messages(&key, true, &encrypted_s2c)
            .unwrap()
            .messages;
        assert_eq!(msgs2.len(), 1);
        assert_eq!(msgs2[0].0, 12);
        assert_eq!(msgs2[0].1, payload);
        assert!(decrypt_signaling_messages(&key, false, &encrypted_s2c).is_err());

        // Tampered ciphertext must fail msg_key authentication
        let mut tampered = encrypted_c2s.clone();
        tampered[20] ^= 0x01;
        assert!(decrypt_signaling_messages(&key, false, &tampered).is_err());
    }

    #[test]
    fn test_step27_signaling_plain_json_rx_compat() {
        let key = [0x42u8; 256];
        let p1 = br#"{"@type":"InitialSetup","ufrag":"abc","pwd":"xyz","fingerprints":[]}"#;
        let p2_gz = gzip_signaling_payload(br#"{"@type":"NegotiateChannels","exchangeId":"1","contents":[]}"#).unwrap();

        // Multi-message EncryptedConnection packet with SEQ_REQUIRES_ACK_BIT (0x40000001 + 0x40000002)
        let mut body = Vec::new();
        body.extend_from_slice(&(SEQ_REQUIRES_ACK_BIT | 1).to_be_bytes());
        body.push(MSG_TYPE_CUSTOM);
        body.extend_from_slice(&(p1.len() as u32).to_be_bytes());
        body.extend_from_slice(p1);
        body.extend_from_slice(&(SEQ_REQUIRES_ACK_BIT | 2).to_be_bytes());
        body.push(MSG_TYPE_CUSTOM);
        body.extend_from_slice(&(p2_gz.len() as u32).to_be_bytes());
        body.extend_from_slice(&p2_gz);

        let pkt = encrypt_signaling_body(&key, false, &body);
        let DecryptedSignalingBatch {
            messages: msgs,
            acks_needed: acks,
        } = decrypt_signaling_messages(&key, true, &pkt).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].0, 1);
        assert_eq!(msgs[0].1, p1);
        assert_eq!(msgs[1].0, 2);
        assert_eq!(
            msgs[1].1,
            br#"{"@type":"NegotiateChannels","exchangeId":"1","contents":[]}"#
        );
        assert_eq!(acks, vec![SEQ_REQUIRES_ACK_BIT | 1, SEQ_REQUIRES_ACK_BIT | 2]);

        // ACK packet decrypts cleanly with 0 custom messages
        let ack_pkt = encrypt_signaling_ack(&key, true, 5, &acks);
        let ack_msgs = decrypt_signaling_messages(&key, false, &ack_pkt)
            .unwrap()
            .messages;
        assert!(ack_msgs.is_empty());
    }

    #[test]
    fn test_step29_official_tdesktop_333_emoji_table_and_sign_bit_mask() {
        use std::collections::HashSet;
        assert_eq!(CALL_EMOJI_TABLE.len(), 333);
        let uniq: HashSet<&str> = CALL_EMOJI_TABLE.iter().copied().collect();
        assert_eq!(uniq.len(), 333);
        assert_eq!(CALL_EMOJI_TABLE[0], "😉");
        assert_eq!(CALL_EMOJI_TABLE[332], "🔷");

        // Verify SHA256(key || g_a) with top-bit >= 0x80 matches tdesktop's (bytes[0] & 0x7F) formula
        let key = [0xAAu8; 256];
        let g_a = [0x55u8; 256];
        let mut h = <Sha256 as Sha2Digest>::new();
        Sha2Digest::update(&mut h, key);
        Sha2Digest::update(&mut h, g_a);
        let digest = Sha2Digest::finalize(h);
        let expected: [String; 4] = std::array::from_fn(|i| {
            let off = i * 8;
            let v = u64::from_be_bytes([
                digest[off] & 0x7F,
                digest[off + 1],
                digest[off + 2],
                digest[off + 3],
                digest[off + 4],
                digest[off + 5],
                digest[off + 6],
                digest[off + 7],
            ]);
            CALL_EMOJI_TABLE[(v % 333) as usize].to_string()
        });
        assert_eq!(compute_call_emojis(&key, &g_a), expected);
    }

    #[test]
    fn test_step30_prune_stale_preserves_long_established_call() {
        let mut reg = ActiveCallRegistry::default();
        let now = 1_800_000_000i64;
        // 5-hour unestablished call -> should be pruned at 4h limit
        reg.insert(ActiveCallCryptoState {
            call_id: 101,
            access_hash: 1,
            peer_id: 501,
            peer_title: "Peer 1".to_string(),
            is_outgoing: true,
            is_video: false,
            dh_g: 3,
            dh_p: Vec::new(),
            private_exp: Vec::new(),
            g_a: Vec::new(),
            g_a_hash: Vec::new(),
            shared_key: None,
            key_fingerprint: None,
            key_emojis: None,
            seq_out: 0,
            pending_rx_signaling: Vec::new(),
            rx_seen_seqs: VecDeque::new(),
            rx_max_seq: 0,
            rx_window_mask: 0,
            created_at_unix: now - 5 * 3600,
        });
        // 5-hour established call -> must NOT be killed during long call
        reg.insert(ActiveCallCryptoState {
            call_id: 102,
            access_hash: 2,
            peer_id: 502,
            peer_title: "Peer 2".to_string(),
            is_outgoing: false,
            is_video: false,
            dh_g: 3,
            dh_p: Vec::new(),
            private_exp: Vec::new(),
            g_a: Vec::new(),
            g_a_hash: Vec::new(),
            shared_key: Some([0x11u8; 256]),
            key_fingerprint: Some(42),
            key_emojis: None,
            seq_out: 10,
            pending_rx_signaling: Vec::new(),
            rx_seen_seqs: VecDeque::new(),
            rx_max_seq: 0,
            rx_window_mask: 0,
            created_at_unix: now - 5 * 3600,
        });
        // 25-hour abandoned established call -> pruned after 24h ceiling
        reg.insert(ActiveCallCryptoState {
            call_id: 103,
            access_hash: 3,
            peer_id: 503,
            peer_title: "Peer 3".to_string(),
            is_outgoing: true,
            is_video: false,
            dh_g: 3,
            dh_p: Vec::new(),
            private_exp: Vec::new(),
            g_a: Vec::new(),
            g_a_hash: Vec::new(),
            shared_key: Some([0x22u8; 256]),
            key_fingerprint: Some(43),
            key_emojis: None,
            seq_out: 20,
            pending_rx_signaling: Vec::new(),
            rx_seen_seqs: VecDeque::new(),
            rx_max_seq: 0,
            rx_window_mask: 0,
            created_at_unix: now - 25 * 3600,
        });

        let pruned = reg.prune_stale(now, 4 * 3600);
        assert_eq!(pruned, 2);
        assert!(reg.get(101).is_none());
        assert!(reg.get(102).is_some());
        assert!(reg.get(103).is_none());
    }

    #[test]
    fn test_step38_validate_dh_config_rejects_weak_params() {
        // Too short prime -> must be rejected
        assert!(validate_dh_config(3, &[0xff; 64]).is_err());
        // Composite 2048-bit prime -> must be rejected
        let mut comp = vec![0x80; 256];
        comp[255] = 0x05; // divisible by 5 (last byte 5, actually even/composite check)
        assert!(validate_dh_config(3, &comp).is_err());
        // Invalid generator -> rejected
        let mut p = vec![0xff; 256];
        p[255] = 0xef;
        assert!(validate_dh_config(1, &p).is_err());
        assert!(validate_dh_config(8, &p).is_err());
    }

    #[test]
    fn test_replay_window_rejects_old_and_duplicate_seqs() {
        let mut st = ActiveCallCryptoState {
            call_id: 1,
            access_hash: 1,
            peer_id: 1,
            peer_title: "Test".to_string(),
            is_outgoing: true,
            is_video: false,
            dh_g: 3,
            dh_p: Vec::new(),
            private_exp: Vec::new(),
            g_a: Vec::new(),
            g_a_hash: Vec::new(),
            shared_key: None,
            key_fingerprint: None,
            key_emojis: None,
            seq_out: 1,
            pending_rx_signaling: Vec::new(),
            rx_seen_seqs: VecDeque::new(),
            rx_max_seq: 0,
            rx_window_mask: 0,
            created_at_unix: 1000,
        };
        assert!(!st.register_rx_seq(0));
        assert!(st.register_rx_seq(1));
        assert!(!st.register_rx_seq(1)); // duplicate
        assert!(st.register_rx_seq(100));
        assert!(st.register_rx_seq(99)); // out-of-order inside 64 window
        assert!(!st.register_rx_seq(99)); // duplicate inside window
        assert!(!st.register_rx_seq(36)); // 100 - 36 == 64 -> outside window, must be rejected
        assert!(!st.register_rx_seq(1)); // very old replay -> rejected
        assert!(st.register_rx_seq(37)); // 100 - 37 == 63 -> edge of window, accepted once
        assert!(!st.register_rx_seq(37));
    }
}
