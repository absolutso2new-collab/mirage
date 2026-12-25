use anyhow::{anyhow, Result};
use grammers_tl_types as tl;
use num_bigint::{BigInt, BigUint, Sign};
use sha2::{Digest, Sha256, Sha512};

fn sha256_bytes(parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

pub fn hmac_sha512(key: &[u8], data: &[u8]) -> [u8; 64] {
    const BLOCK_SIZE: usize = 128;
    let mut k_pad = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let mut h = Sha512::new();
        h.update(key);
        let digest: [u8; 64] = h.finalize().into();
        k_pad[..64].copy_from_slice(&digest);
    } else {
        k_pad[..key.len()].copy_from_slice(key);
    }

    let mut i_key_pad = [0x36u8; BLOCK_SIZE];
    let mut o_key_pad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        i_key_pad[i] ^= k_pad[i];
        o_key_pad[i] ^= k_pad[i];
    }

    let mut inner = Sha512::new();
    inner.update(i_key_pad);
    inner.update(data);
    let inner_digest: [u8; 64] = inner.finalize().into();

    let mut outer = Sha512::new();
    outer.update(o_key_pad);
    outer.update(inner_digest);
    outer.finalize().into()
}

pub fn pbkdf2_hmac_sha512_64(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 64] {
    let mut block_input = Vec::with_capacity(salt.len() + 4);
    block_input.extend_from_slice(salt);
    block_input.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha512(password, &block_input);
    let mut t = u;
    for _ in 1..iterations {
        u = hmac_sha512(password, &u);
        for i in 0..64 {
            t[i] ^= u[i];
        }
    }
    t
}

fn sh(data: &[u8], salt: &[u8]) -> [u8; 32] {
    sha256_bytes(&[salt, data, salt])
}

fn ph1(password: &[u8], salt1: &[u8], salt2: &[u8]) -> [u8; 32] {
    let s1 = sh(password, salt1);
    sh(&s1, salt2)
}

pub fn ph2(password: &[u8], salt1: &[u8], salt2: &[u8]) -> [u8; 32] {
    let hash1 = ph1(password, salt1, salt2);
    let dk = pbkdf2_hmac_sha512_64(&hash1, salt1, 100_000);
    sh(&dk, salt2)
}

fn pad_to_256(data: &[u8]) -> [u8; 256] {
    let mut out = [0u8; 256];
    let len = data.len().min(256);
    out[256 - len..].copy_from_slice(&data[data.len() - len..]);
    out
}

fn rem_euclid_big(val: BigInt, modulus: &BigInt) -> BigInt {
    let r = val % modulus;
    if r.sign() == Sign::Minus {
        r + modulus
    } else {
        r
    }
}

pub fn check_p_len_and_g(p: &[u8], g: i32) -> bool {
    if p.len() != 256 || (p[0] & 0x80) == 0 || (p[255] & 1) == 0 || !(2..=7).contains(&g) {
        return false;
    }
    crate::calls::validate_dh_config(g, p).is_ok()
}

pub fn calculate_srp_m1_ga(
    salt1: &[u8],
    salt2: &[u8],
    p: &[u8],
    g: i32,
    g_b: &[u8],
    a: &[u8],
    password: &[u8],
) -> Result<([u8; 32], [u8; 256])> {
    if !check_p_len_and_g(p, g) {
        return Err(anyhow!("Invalid SRP p/g parameters from Telegram"));
    }
    if g_b.is_empty() || g_b.len() > 256 {
        return Err(anyhow!("Invalid SRP g_b length: {}", g_b.len()));
    }

    let big_p = BigInt::from_bytes_be(Sign::Plus, p);
    if big_p <= BigInt::from(1u32) {
        return Err(anyhow!("Invalid SRP modulus p"));
    }
    let g_b_pad = pad_to_256(g_b);
    let a_pad = pad_to_256(a);

    let g_byte = [g as u8];
    let g_for_hash = pad_to_256(&g_byte);

    let big_g_b = BigInt::from_bytes_be(Sign::Plus, &g_b_pad);
    if big_g_b <= BigInt::from(0u32) || big_g_b >= big_p {
        return Err(anyhow!("Invalid SRP g_b out of range (0 < g_b < p)"));
    }
    let big_g = BigInt::from(g as u32);
    let big_a = BigInt::from_bytes_be(Sign::Plus, &a_pad);

    let k = sha256_bytes(&[p, &g_for_hash]);
    let big_k = BigInt::from_bytes_be(Sign::Plus, &k);

    let g_a_big = big_g.modpow(&big_a, &big_p);
    if g_a_big <= BigInt::from(0u32) || g_a_big >= big_p {
        return Err(anyhow!("Invalid SRP g_a out of range"));
    }
    let g_a = pad_to_256(&g_a_big.to_bytes_be().1);

    let u = sha256_bytes(&[&g_a, &g_b_pad]);
    let big_u = BigInt::from_bytes_be(Sign::Plus, &u);
    if big_u == BigInt::from(0u32) {
        return Err(anyhow!("Invalid SRP parameter u == 0"));
    }

    let x = ph2(password, salt1, salt2);
    let big_x = BigInt::from_bytes_be(Sign::Plus, &x);

    let big_v = big_g.modpow(&big_x, &big_p);
    let k_v = (big_k * big_v) % &big_p;
    let big_t = rem_euclid_big(big_g_b - k_v, &big_p);

    let exp = big_a + (big_u * big_x);
    let big_s_a = big_t.modpow(&exp, &big_p);
    let s_a_pad = pad_to_256(&big_s_a.to_bytes_be().1);
    let k_a = sha256_bytes(&[&s_a_pad]);

    let h_p = sha256_bytes(&[p]);
    let h_g = sha256_bytes(&[&g_for_hash]);
    let mut p_xor_g = [0u8; 32];
    for i in 0..32 {
        p_xor_g[i] = h_p[i] ^ h_g[i];
    }
    let h_s1 = sha256_bytes(&[salt1]);
    let h_s2 = sha256_bytes(&[salt2]);
    let m1 = sha256_bytes(&[&p_xor_g, &h_s1, &h_s2, &g_a, &g_b_pad, &k_a]);

    Ok((m1, g_a))
}

pub fn build_input_check_password_srp(
    pwd: &tl::types::account::Password,
    current_password: Option<&str>,
) -> Result<tl::enums::InputCheckPasswordSrp> {
    if !pwd.has_password {
        return Ok(tl::enums::InputCheckPasswordSrp::InputCheckPasswordEmpty);
    }
    let pass = current_password
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Введите текущий облачный пароль 2FA"))?;

    let current_algo = pwd
        .current_algo
        .as_ref()
        .ok_or_else(|| anyhow!("Сервер не прислал current_algo для 2FA"))?;
    let tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(alg) =
        current_algo
    else {
        return Err(anyhow!("Неподдерживаемый алгоритм 2FA (KDF)"));
    };
    let srp_b = pwd
        .srp_b
        .as_deref()
        .ok_or_else(|| anyhow!("Сервер не прислал srp_B"))?;
    let srp_id = pwd
        .srp_id
        .ok_or_else(|| anyhow!("Сервер не прислал srp_id"))?;

    let mut random_a = [0u8; 256];
    getrandom::getrandom(&mut random_a).map_err(|e| anyhow!("RNG error: {e}"))?;

    let (m1, g_a) = calculate_srp_m1_ga(
        &alg.salt1,
        &alg.salt2,
        &alg.p,
        alg.g,
        srp_b,
        &random_a,
        pass.as_bytes(),
    )?;

    Ok(tl::enums::InputCheckPasswordSrp::Srp(
        tl::types::InputCheckPasswordSrp {
            srp_id,
            a: g_a.to_vec(),
            m1: m1.to_vec(),
        },
    ))
}

pub fn build_new_password_settings(
    pwd: &tl::types::account::Password,
    new_password: Option<&str>,
    hint: Option<&str>,
    email: Option<&str>,
) -> Result<tl::enums::account::PasswordInputSettings> {
    let tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(
        mut new_alg,
    ) = pwd.new_algo.clone()
    else {
        return Err(anyhow!("Неподдерживаемый new_algo от Telegram"));
    };
    if !check_p_len_and_g(&new_alg.p, new_alg.g) {
        return Err(anyhow!("Некорректные параметры p/g в new_algo"));
    }

    match new_password.filter(|s| !s.is_empty()) {
        Some(np) => {
            let mut extra_salt = [0u8; 32];
            getrandom::getrandom(&mut extra_salt).map_err(|e| anyhow!("RNG error: {e}"))?;
            new_alg.salt1.extend_from_slice(&extra_salt);

            let x = ph2(np.as_bytes(), &new_alg.salt1, &new_alg.salt2);
            let big_p = BigUint::from_bytes_be(&new_alg.p);
            let big_g = BigUint::from(new_alg.g as u32);
            let big_x = BigUint::from_bytes_be(&x);
            let v = big_g.modpow(&big_x, &big_p);
            let v_pad = pad_to_256(&v.to_bytes_be());

            let clean_email = email
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            Ok(tl::enums::account::PasswordInputSettings::Settings(
                tl::types::account::PasswordInputSettings {
                    new_algo: Some(
                        tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(
                            new_alg,
                        ),
                    ),
                    new_password_hash: Some(v_pad.to_vec()),
                    hint: Some(hint.unwrap_or("").trim().to_string()),
                    email: clean_email,
                    new_secure_settings: None,
                },
            ))
        }
        None => {
            // Disable 2FA password (matches tdesktop PasscodeBox::turnOffCloudPassword)
            Ok(tl::enums::account::PasswordInputSettings::Settings(
                tl::types::account::PasswordInputSettings {
                    new_algo: Some(
                        tl::enums::PasswordKdfAlgo::Sha256Sha256Pbkdf2Hmacsha512iter100000Sha256ModPow(
                            new_alg,
                        ),
                    ),
                    new_password_hash: Some(Vec::new()),
                    hint: Some(String::new()),
                    email: Some(String::new()),
                    new_secure_settings: None,
                },
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step41_srp_official_vector() {
        let salt1 = vec![
            0x5f, 0x48, 0x3c, 0x38, 0xbd, 0x09, 0x86, 0xe7, 0xcd, 0xc9, 0x5a, 0xe1, 0x38, 0xef,
            0x4f, 0x49, 0xb9, 0x51, 0xc1, 0xf8, 0x1c, 0x71, 0x3f, 0xec, 0xde, 0xf3, 0xaf, 0x69,
            0x2c, 0xec, 0x4b, 0x47, 0x16, 0xac, 0x9b, 0x77, 0x0a, 0x19, 0x5e, 0xbe,
        ];
        let salt2 = vec![
            0xb6, 0x16, 0xfc, 0x6b, 0xbe, 0xdf, 0x51, 0x11, 0x19, 0xc5, 0xed, 0x34, 0x62, 0x95,
            0x27, 0xf1,
        ];
        let g = 3i32;
        let p = vec![
            0xc7, 0x1c, 0xae, 0xb9, 0xc6, 0xb1, 0xc9, 0x04, 0x8e, 0x6c, 0x52, 0x2f, 0x70, 0xf1,
            0x3f, 0x73, 0x98, 0x0d, 0x40, 0x23, 0x8e, 0x3e, 0x21, 0xc1, 0x49, 0x34, 0xd0, 0x37,
            0x56, 0x3d, 0x93, 0x0f, 0x48, 0x19, 0x8a, 0x0a, 0xa7, 0xc1, 0x40, 0x58, 0x22, 0x94,
            0x93, 0xd2, 0x25, 0x30, 0xf4, 0xdb, 0xfa, 0x33, 0x6f, 0x6e, 0x0a, 0xc9, 0x25, 0x13,
            0x95, 0x43, 0xae, 0xd4, 0x4c, 0xce, 0x7c, 0x37, 0x20, 0xfd, 0x51, 0xf6, 0x94, 0x58,
            0x70, 0x5a, 0xc6, 0x8c, 0xd4, 0xfe, 0x6b, 0x6b, 0x13, 0xab, 0xdc, 0x97, 0x46, 0x51,
            0x29, 0x69, 0x32, 0x84, 0x54, 0xf1, 0x8f, 0xaf, 0x8c, 0x59, 0x5f, 0x64, 0x24, 0x77,
            0xfe, 0x96, 0xbb, 0x2a, 0x94, 0x1d, 0x5b, 0xcd, 0x1d, 0x4a, 0xc8, 0xcc, 0x49, 0x88,
            0x07, 0x08, 0xfa, 0x9b, 0x37, 0x8e, 0x3c, 0x4f, 0x3a, 0x90, 0x60, 0xbe, 0xe6, 0x7c,
            0xf9, 0xa4, 0xa4, 0xa6, 0x95, 0x81, 0x10, 0x51, 0x90, 0x7e, 0x16, 0x27, 0x53, 0xb5,
            0x6b, 0x0f, 0x6b, 0x41, 0x0d, 0xba, 0x74, 0xd8, 0xa8, 0x4b, 0x2a, 0x14, 0xb3, 0x14,
            0x4e, 0x0e, 0xf1, 0x28, 0x47, 0x54, 0xfd, 0x17, 0xed, 0x95, 0x0d, 0x59, 0x65, 0xb4,
            0xb9, 0xdd, 0x46, 0x58, 0x2d, 0xb1, 0x17, 0x8d, 0x16, 0x9c, 0x6b, 0xc4, 0x65, 0xb0,
            0xd6, 0xff, 0x9c, 0xa3, 0x92, 0x8f, 0xef, 0x5b, 0x9a, 0xe4, 0xe4, 0x18, 0xfc, 0x15,
            0xe8, 0x3e, 0xbe, 0xa0, 0xf8, 0x7f, 0xa9, 0xff, 0x5e, 0xed, 0x70, 0x05, 0x0d, 0xed,
            0x28, 0x49, 0xf4, 0x7b, 0xf9, 0x59, 0xd9, 0x56, 0x85, 0x0c, 0xe9, 0x29, 0x85, 0x1f,
            0x0d, 0x81, 0x15, 0xf6, 0x35, 0xb1, 0x05, 0xee, 0x2e, 0x4e, 0x15, 0xd0, 0x4b, 0x24,
            0x54, 0xbf, 0x6f, 0x4f, 0xad, 0xf0, 0x34, 0xb1, 0x04, 0x03, 0x11, 0x9c, 0xd8, 0xe3,
            0xb9, 0x2f, 0xcc, 0x5b,
        ];
        let g_b = vec![
            0x93, 0xf7, 0x0e, 0xbd, 0x50, 0xf6, 0x42, 0x6a, 0xca, 0x25, 0x68, 0x76, 0x95, 0x99,
            0xf9, 0x1f, 0x24, 0xd0, 0x12, 0x84, 0xcc, 0x51, 0xa4, 0x49, 0xe6, 0x2d, 0xcc, 0x15,
            0x27, 0xdf, 0xe5, 0x01, 0x26, 0xb2, 0xaa, 0x44, 0x23, 0x8e, 0x4f, 0xb2, 0x33, 0x14,
            0x19, 0xed, 0x4a, 0xeb, 0xf1, 0xa0, 0xae, 0x15, 0xe0, 0x3a, 0xbd, 0x18, 0xbf, 0xc5,
            0x2c, 0xa6, 0xba, 0xec, 0x56, 0x4c, 0x13, 0xb5, 0xa1, 0xd2, 0xe3, 0x57, 0x79, 0x98,
            0x97, 0x75, 0x7b, 0xb7, 0x36, 0xfd, 0xc2, 0xce, 0xb1, 0xb5, 0x6a, 0xac, 0xf1, 0x9a,
            0xb3, 0x54, 0x8d, 0x6d, 0x92, 0x2a, 0x52, 0x2f, 0x0b, 0x51, 0xf4, 0x01, 0x24, 0xc3,
            0xbc, 0x99, 0x36, 0xaf, 0xf3, 0xe1, 0xdc, 0xfb, 0xea, 0x39, 0xac, 0x9a, 0xd2, 0xad,
            0xdc, 0x6a, 0xf0, 0xad, 0x30, 0x78, 0x32, 0x78, 0xbb, 0xb8, 0x4c, 0xab, 0x0e, 0xd8,
            0x46, 0x4b, 0x0f, 0xfe, 0xb2, 0xb0, 0xc9, 0x3a, 0x39, 0xa5, 0xd9, 0x7d, 0xba, 0x01,
            0x05, 0x67, 0x2c, 0xa5, 0x47, 0x53, 0x73, 0xd8, 0xd2, 0x3e, 0x54, 0xa6, 0xac, 0x9b,
            0xed, 0x95, 0x19, 0xe8, 0xbe, 0xf4, 0xf0, 0x07, 0x19, 0xf5, 0xad, 0x56, 0x15, 0x1b,
            0xe5, 0x53, 0x76, 0x48, 0xdf, 0x2f, 0x8e, 0x3e, 0x72, 0x65, 0xcb, 0x57, 0xfb, 0x94,
            0xa0, 0x54, 0xce, 0x2a, 0x82, 0xb8, 0xcc, 0x66, 0x4a, 0xd0, 0x60, 0xe0, 0xd6, 0xc6,
            0xdf, 0x18, 0x79, 0x34, 0x54, 0x40, 0xeb, 0x97, 0x7f, 0xa0, 0xf2, 0xd3, 0x6f, 0x31,
            0xa2, 0x53, 0xd8, 0x91, 0x77, 0x32, 0xf1, 0x33, 0xd4, 0x00, 0x33, 0xa3, 0x4b, 0x61,
            0x52, 0x96, 0x9b, 0x60, 0x0d, 0x59, 0xcd, 0xab, 0xfe, 0xa2, 0xab, 0x23, 0x93, 0xad,
            0x65, 0x9e, 0x56, 0xd6, 0x6e, 0x13, 0x60, 0x5b, 0x1f, 0x61, 0xe4, 0x8e, 0x3c, 0xd6,
            0x5c, 0x0f, 0x58, 0xac,
        ];
        let a = vec![
            0xbf, 0x31, 0x57, 0x4f, 0x34, 0xfc, 0xe1, 0xe5, 0x38, 0x91, 0xc5, 0x9b, 0x7f, 0x62,
            0x46, 0x8a, 0x0c, 0xa6, 0x82, 0xda, 0x85, 0x85, 0xdf, 0x8d, 0xe0, 0xa1, 0x88, 0x73,
            0x35, 0x97, 0x55, 0xfb, 0xb1, 0x81, 0x88, 0x78, 0xa9, 0xee, 0x91, 0x9b, 0xb1, 0xe9,
            0x4d, 0x20, 0xc5, 0xf0, 0x60, 0x7e, 0x02, 0xa3, 0x31, 0x76, 0x19, 0x9b, 0xf3, 0x22,
            0x02, 0x56, 0xc9, 0xea, 0x1a, 0x69, 0xf3, 0x95, 0xa5, 0x15, 0xd2, 0x05, 0x39, 0xd8,
            0x8c, 0xda, 0x75, 0x0a, 0x52, 0x52, 0xfb, 0x86, 0x4f, 0x57, 0x3f, 0x2b, 0x03, 0x2f,
            0x3b, 0x46, 0x7d, 0x08, 0xb3, 0x4f, 0xd9, 0xc8, 0x9d, 0x1c, 0x5d, 0x06, 0x27, 0x8e,
            0x11, 0x3e, 0x51, 0xd4, 0xe8, 0x93, 0xc1, 0xc0, 0x27, 0x45, 0x5a, 0xf4, 0x65, 0x3f,
            0x09, 0x66, 0x07, 0xa4, 0x15, 0x6d, 0x94, 0xfb, 0x8e, 0x1d, 0xc7, 0xce, 0xe5, 0xbf,
            0xe3, 0x28, 0x50, 0x98, 0x2f, 0x94, 0x1a, 0xe4, 0x41, 0x4e, 0x83, 0xbf, 0x22, 0xdf,
            0x56, 0x27, 0x0b, 0x43, 0xb7, 0xcc, 0xc4, 0x4c, 0x26, 0xd4, 0x08, 0x86, 0x46, 0x4d,
            0xa8, 0xe3, 0x44, 0xa8, 0x54, 0x07, 0x95, 0xb8, 0xf6, 0x9b, 0x8f, 0x50, 0x85, 0x52,
            0xa7, 0x23, 0xcd, 0x69, 0x31, 0xe1, 0xd6, 0x92, 0x04, 0xe8, 0xe9, 0xdc, 0x05, 0x6f,
            0x0a, 0x2a, 0x10, 0xa0, 0xd7, 0x95, 0x1e, 0x35, 0x5f, 0x3e, 0xde, 0xf5, 0xa5, 0xe1,
            0x8a, 0x90, 0x91, 0x29, 0x5a, 0x51, 0xeb, 0x9d, 0xb1, 0x0b, 0x8b, 0x0d, 0x30, 0x48,
            0x9c, 0x8d, 0x29, 0xbc, 0x0c, 0xd8, 0x6e, 0x97, 0x78, 0x1f, 0x5e, 0x30, 0xc5, 0xb6,
            0xbf, 0xe7, 0xca, 0xf4, 0xaa, 0xe8, 0x1b, 0x28, 0x2e, 0x65, 0x3a, 0xc4, 0x8a, 0xa1,
            0xa8, 0xfd, 0xe7, 0x89, 0x72, 0x2b, 0xc0, 0x4f, 0x43, 0x20, 0xcd, 0x9f, 0x86, 0x84,
            0x9f, 0xe0, 0x5c, 0xa4,
        ];
        let password = b"234567";
        let (m1, g_a) = calculate_srp_m1_ga(&salt1, &salt2, &p, g, &g_b, &a, password).unwrap();
        let expected_m1 = [
            77, 122, 244, 18, 197, 162, 231, 177, 84, 103, 55, 107, 209, 24, 184, 83, 96, 78, 104,
            123, 49, 245, 28, 73, 128, 196, 215, 193, 135, 102, 19, 227,
        ];
        let expected_g_a = [
            15, 161, 43, 198, 85, 177, 24, 122, 40, 41, 106, 105, 174, 86, 93, 104, 39, 130, 224,
            206, 176, 90, 8, 156, 12, 65, 193, 220, 233, 131, 220, 127, 74, 83, 67, 78, 167, 142,
            6, 93, 158, 28, 182, 14, 66, 123, 68, 104, 164, 120, 6, 9, 254, 186, 47, 85, 101, 78,
            226, 239, 224, 174, 183, 46, 218, 253, 226, 101, 46, 38, 237, 91, 77, 75, 170, 217,
            210, 163, 129, 128, 106, 246, 52, 22, 191, 98, 99, 223, 69, 164, 61, 133, 190, 84, 1,
            188, 34, 62, 191, 172, 9, 66, 28, 173, 221, 126, 38, 11, 214, 184, 101, 66, 19, 60, 4,
            141, 108, 213, 75, 56, 216, 226, 204, 223, 107, 85, 14, 135, 91, 19, 83, 164, 172, 254,
            50, 146, 255, 181, 106, 15, 88, 178, 163, 144, 39, 201, 191, 221, 145, 253, 76, 83, 29,
            35, 199, 125, 110, 143, 125, 88, 62, 174, 234, 49, 109, 237, 222, 214, 153, 53, 41,
            108, 231, 234, 52, 233, 190, 110, 242, 251, 216, 41, 234, 196, 201, 189, 100, 109, 193,
            86, 62, 71, 247, 123, 145, 67, 28, 160, 2, 207, 121, 252, 20, 157, 150, 130, 114, 131,
            92, 21, 202, 28, 107, 44, 94, 3, 113, 42, 46, 27, 93, 82, 245, 228, 250, 161, 193, 108,
            177, 119, 250, 253, 150, 166, 170, 91, 75, 63, 76, 100, 153, 21, 100, 75, 99, 133, 92,
            251, 56, 86, 31, 241, 127, 237, 251, 138,
        ];
        assert_eq!(m1, expected_m1);
        assert_eq!(g_a, expected_g_a);
    }
}
