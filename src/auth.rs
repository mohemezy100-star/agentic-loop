//! Local credentials and session tokens, hashed at rest.
//!
//! Passwords are stored as salted, iterated SHA-256 hashes;
//! session tokens are random, and only their hash is kept with an
//! expiry — a stolen session database reveals no usable token.
//! All comparisons are constant-time. Cookies are HttpOnly plus
//! SameSite=Strict. (Std-only: SHA-256 is implemented here; a
//! memory-hard KDF would need a crate, noted as a known risk.)

use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

// ============================ SETTINGS ============================
pub const SESSION_TTL_SECS: u64 = 8 * 60 * 60;
pub const HASH_ROUNDS: usize = 10_000;
pub const COOKIE_NAME: &str = "agentic_session";
// ==================================================================

pub struct Auth {
    user: String,
    salt: String,
    password_hash: String,
    sessions: Vec<(String, u64)>, // (token hash, expiry secs)
}

impl Auth {
    pub fn new(user: &str, password: &str) -> Auth {
        let salt = random_hex(16);
        Auth {
            user: user.to_string(),
            password_hash: hash_password(&salt, password),
            salt,
            sessions: Vec::new(),
        }
    }

    /// Verify credentials; on success mint a session token.
    /// The caller gets the raw token once (for the cookie); only
    /// its hash is stored here.
    pub fn login(&mut self, user: &str, password: &str) -> Option<String> {
        let candidate = hash_password(&self.salt, password);
        let user_ok = constant_time_eq(user.as_bytes(), self.user.as_bytes());
        let pass_ok = constant_time_eq(candidate.as_bytes(), self.password_hash.as_bytes());
        if !(user_ok && pass_ok) {
            return None;
        }
        let token = random_hex(32);
        self.sessions
            .push((sha256_hex(token.as_bytes()), now_secs() + SESSION_TTL_SECS));
        Some(token)
    }

    pub fn valid_session(&mut self, token: &str) -> bool {
        let now = now_secs();
        self.sessions.retain(|(_, expiry)| *expiry > now);
        let hash = sha256_hex(token.as_bytes());
        self.sessions
            .iter()
            .any(|(stored, _)| constant_time_eq(stored.as_bytes(), hash.as_bytes()))
    }

    pub fn logout(&mut self, token: &str) {
        let hash = sha256_hex(token.as_bytes());
        self.sessions
            .retain(|(stored, _)| !constant_time_eq(stored.as_bytes(), hash.as_bytes()));
    }

    /// Stored session hashes, for tests/audits. Never raw tokens.
    pub fn stored_hashes(&self) -> Vec<&str> {
        self.sessions
            .iter()
            .map(|(hash, _)| hash.as_str())
            .collect()
    }
}

pub fn session_cookie(token: &str) -> String {
    format!("{COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={SESSION_TTL_SECS}")
}

pub fn token_from_cookie(header: &str) -> Option<&str> {
    header.split(';').find_map(|part| {
        part.trim()
            .strip_prefix(COOKIE_NAME)
            .and_then(|rest| rest.strip_prefix('='))
    })
}

/// Constant-time equality: no early exit on mismatch.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    diff == 0
}

fn hash_password(salt: &str, password: &str) -> String {
    let mut hash = sha256_hex(format!("{salt}:{password}").as_bytes());
    for _ in 1..HASH_ROUNDS {
        hash = sha256_hex(format!("{salt}:{hash}").as_bytes());
    }
    hash
}

fn random_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut buffer))
        .is_ok();
    if !filled {
        // Fallback: time + pid mixing (weaker; urandom is expected).
        let seed = now_secs() ^ (std::process::id() as u64) << 32;
        for (i, byte) in buffer.iter_mut().enumerate() {
            *byte = ((seed >> (i % 8 * 8)) & 0xff) as u8 ^ (i as u8).wrapping_mul(31);
        }
    }
    buffer.iter().map(|b| format!("{b:02x}")).collect()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// SHA-256 (FIPS 180-4), compact std-only implementation.
pub fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (input.len() as u64) * 8;
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }
    h.iter().map(|word| format!("{word:08x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector_and_login_flow() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut auth = Auth::new("admin", "correct horse");
        assert!(auth.login("admin", "wrong").is_none());
        let token = auth.login("admin", "correct horse");
        assert!(token.is_some());
        if let Some(token) = token {
            assert!(auth.valid_session(&token));
            // Stolen database reveals no usable token.
            assert!(!auth.stored_hashes().contains(&token.as_str()));
            auth.logout(&token);
            assert!(!auth.valid_session(&token));
        }
    }

    #[test]
    fn cookie_is_httponly_samesite_strict() {
        let cookie = session_cookie("abc123");
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Strict"));
        assert_eq!(
            token_from_cookie(&format!("other=1; {COOKIE_NAME}=abc123")),
            Some("abc123")
        );
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"diff"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }
}
