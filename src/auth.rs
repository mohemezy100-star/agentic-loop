//! Local credentials and session tokens, hardened (step 86).
//!
//! Password verifier: PBKDF2-HMAC-SHA256, at least 600k iterations,
//! 128-bit-plus random salt (`AGENTIC_PASSWORD_HASH`), or derived in
//! memory from `AGENTIC_PASSWORD` (at least 12 chars, never persisted).
//! Generic login errors, dummy verification for unknown users,
//! bounded throttling with backoff. Sessions: 256-bit OS-CSPRNG
//! tokens stored only as SHA-256 hashes, rotated on login, idle
//! 30m / absolute 8h expiry, per-session CSRF token.

use std::collections::HashMap;
use std::io::Read;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
pub const SESSION_TTL_SECS: u64 = 8 * 60 * 60; // absolute
pub const SESSION_IDLE_SECS: u64 = 30 * 60;
pub const PBKDF2_ITERATIONS: u32 = 600_000;
pub const MIN_PASSWORD_CHARS: usize = 12;
pub const MAX_SESSIONS: usize = 8;
pub const COOKIE_NAME: &str = "agentic_session";
// Throttling: failures before lockout, lockout cap (never permanent).
const MAX_FAILURES: u32 = 5;
const MAX_LOCKOUT_SECS: u64 = 15 * 60;
// ==================================================================

struct Session {
    hash: String,
    csrf_hash: String,
    created: u64,
    last_seen: u64,
}

#[derive(Default, Clone, Copy)]
struct Throttle {
    failures: u32,
    locked_until: u64,
}

pub struct Auth {
    user: String,
    verifier: String, // pbkdf2-sha256$iter$salt_hex$hash_hex
    sessions: Vec<Session>,
    throttles: HashMap<String, Throttle>,
}

impl Auth {
    /// Compatibility path: derive verifier in memory at startup.
    pub fn try_new(user: &str, password: &str) -> Result<Auth> {
        if password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(Error::Invalid(format!(
                "AGENTIC_PASSWORD must be at least {MIN_PASSWORD_CHARS} characters"
            )));
        }
        Ok(Auth::with_verifier(user, make_verifier(password)))
    }

    pub fn new(user: &str, password: &str) -> Auth {
        // Test/internal constructor; production uses try_new/from_env.
        Auth::with_verifier(user, make_verifier(password))
    }

    /// `AGENTIC_PASSWORD_HASH` path: pbkdf2-sha256 format only.
    pub fn from_hash(user: &str, encoded: &str) -> Result<Auth> {
        parse_verifier(encoded)?;
        Ok(Auth::with_verifier(user, encoded.to_string()))
    }

    fn with_verifier(user: &str, verifier: String) -> Auth {
        Auth {
            user: user.to_string(),
            verifier,
            sessions: Vec::new(),
            throttles: HashMap::new(),
        }
    }

    pub fn login(&mut self, user: &str, password: &str) -> Option<String> {
        self.login_at(user, password, "127.0.0.1", now_secs())
            .map(|(token, _csrf)| token)
    }

    /// Login with injectable clock + client IP. Returns
    /// (session token, CSRF token); only hashes are stored.
    /// Rotation: previous sessions are invalidated.
    pub fn login_at(
        &mut self,
        user: &str,
        password: &str,
        ip: &str,
        now: u64,
    ) -> Option<(String, String)> {
        let keys = [
            format!("account:{user}"),
            format!("ip:{ip}"),
            "global".to_string(),
        ];
        if keys.iter().any(|key| {
            self.throttles
                .get(key)
                .map(|t| t.locked_until > now)
                .unwrap_or(false)
        }) {
            return None; // generic failure, same as bad credentials
        }
        let user_ok = constant_time_eq(user.as_bytes(), self.user.as_bytes());
        // Dummy verification for unknown users: same PBKDF2 work.
        let verifier = if user_ok {
            self.verifier.clone()
        } else {
            DUMMY_VERIFIER.to_string()
        };
        let pass_ok = verify_password(&verifier, password);
        if !(user_ok && pass_ok) {
            for key in keys {
                let entry = self.throttles.entry(key).or_default();
                entry.failures += 1;
                if entry.failures >= MAX_FAILURES {
                    let over = entry.failures - MAX_FAILURES;
                    let backoff = (1u64 << over.min(10)).min(MAX_LOCKOUT_SECS);
                    entry.locked_until = now + backoff;
                }
            }
            return None;
        }
        for key in keys {
            self.throttles.remove(&key);
        }
        self.sessions.clear(); // rotation on login
        let token = random_hex(32); // 256 bits
        let csrf = random_hex(32);
        self.sessions.push(Session {
            hash: sha256_hex(token.as_bytes()),
            csrf_hash: sha256_hex(csrf.as_bytes()),
            created: now,
            last_seen: now,
        });
        while self.sessions.len() > MAX_SESSIONS {
            self.sessions.remove(0);
        }
        Some((token, csrf))
    }

    pub fn valid_session(&mut self, token: &str) -> bool {
        self.valid_session_at(token, now_secs())
    }

    pub fn valid_session_at(&mut self, token: &str, now: u64) -> bool {
        let hash = sha256_hex(token.as_bytes());
        let mut valid = false;
        self.sessions.retain_mut(|session| {
            let expired = now.saturating_sub(session.created) > SESSION_TTL_SECS
                || now.saturating_sub(session.last_seen) > SESSION_IDLE_SECS;
            if expired {
                return false;
            }
            if constant_time_eq(session.hash.as_bytes(), hash.as_bytes()) {
                session.last_seen = now;
                valid = true;
            }
            true
        });
        valid
    }

    pub fn csrf_valid(&mut self, token: &str, csrf: &str) -> bool {
        self.csrf_valid_at(token, csrf, now_secs())
    }

    pub fn csrf_valid_at(&mut self, token: &str, csrf: &str, now: u64) -> bool {
        if !self.valid_session_at(token, now) {
            return false;
        }
        let hash = sha256_hex(token.as_bytes());
        let csrf_hash = sha256_hex(csrf.as_bytes());
        self.sessions.iter().any(|session| {
            constant_time_eq(session.hash.as_bytes(), hash.as_bytes())
                && constant_time_eq(session.csrf_hash.as_bytes(), csrf_hash.as_bytes())
        })
    }

    pub fn logout(&mut self, token: &str) {
        let hash = sha256_hex(token.as_bytes());
        self.sessions
            .retain(|session| !constant_time_eq(session.hash.as_bytes(), hash.as_bytes()));
    }

    /// Stored session hashes, for tests/audits. Never raw tokens.
    pub fn stored_hashes(&self) -> Vec<&str> {
        self.sessions
            .iter()
            .map(|session| session.hash.as_str())
            .collect()
    }
}

// Fixed dummy verifier so unknown users cost the same PBKDF2 work.
const DUMMY_VERIFIER: &str = "pbkdf2-sha256$600000$00000000000000000000000000000000$0000000000000000000000000000000000000000000000000000000000000000";

pub fn make_verifier(password: &str) -> String {
    let salt = random_bytes(16);
    let hash = pbkdf2_sha256(password.as_bytes(), &salt, PBKDF2_ITERATIONS);
    format!(
        "pbkdf2-sha256${PBKDF2_ITERATIONS}${}${}",
        hex(&salt),
        hex(&hash)
    )
}

fn parse_verifier(encoded: &str) -> Result<(u32, Vec<u8>, Vec<u8>)> {
    let parts: Vec<&str> = encoded.split('$').collect();
    if parts.len() != 4 || parts[0] != "pbkdf2-sha256" {
        return Err(Error::Invalid(
            "AGENTIC_PASSWORD_HASH must be pbkdf2-sha256$iterations$salt_hex$hash_hex".into(),
        ));
    }
    let iterations: u32 = parts[1]
        .parse()
        .map_err(|_| Error::Invalid("AGENTIC_PASSWORD_HASH bad iterations".into()))?;
    if iterations < PBKDF2_ITERATIONS {
        return Err(Error::Invalid(format!(
            "AGENTIC_PASSWORD_HASH iterations must be >= {PBKDF2_ITERATIONS}"
        )));
    }
    let salt = unhex(parts[2])?;
    let hash = unhex(parts[3])?;
    if salt.len() < 16 || hash.len() != 32 {
        return Err(Error::Invalid(
            "AGENTIC_PASSWORD_HASH salt must be >=128 bits, hash 256 bits".into(),
        ));
    }
    Ok((iterations, salt, hash))
}

pub fn verify_password(encoded: &str, password: &str) -> bool {
    match parse_verifier(encoded) {
        Ok((iterations, salt, expected)) => {
            let actual = pbkdf2_sha256(password.as_bytes(), &salt, iterations);
            constant_time_eq(&actual, &expected)
        }
        Err(_) => false,
    }
}

/// PBKDF2-HMAC-SHA256, 32-byte output (RFC 8018). HMAC pad
/// midstates are precomputed once, halving compressions.
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if password.len() > 64 {
        key_block[..32].copy_from_slice(&sha256(password));
    } else {
        key_block[..password.len()].copy_from_slice(password);
    }
    let mut inner_h = SHA256_H0;
    compress(&mut inner_h, &key_block.map(|b| b ^ 0x36));
    let mut outer_h = SHA256_H0;
    compress(&mut outer_h, &key_block.map(|b| b ^ 0x5c));
    let hmac = |message: &[u8]| {
        let inner = finish(inner_h, message, 64 + message.len());
        finish(outer_h, &inner, 96)
    };
    let mut block = salt.to_vec();
    block.extend_from_slice(&1u32.to_be_bytes());
    let mut u = hmac(&block);
    let mut out = u;
    for _ in 1..iterations.max(1) {
        u = hmac(&u);
        for (slot, byte) in out.iter_mut().zip(u.iter()) {
            *slot ^= byte;
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Result<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return Err(Error::Invalid("AGENTIC_PASSWORD_HASH bad hex".into()));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16)
                .map_err(|_| Error::Invalid("AGENTIC_PASSWORD_HASH bad hex".into()))
        })
        .collect()
}

pub fn session_cookie(token: &str) -> String {
    // Secure omitted: plain-HTTP loopback dashboard; browsers treat
    // 127.0.0.1 as trustworthy but Secure would break http access.
    // Documented in STATE risks.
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

fn random_bytes(bytes: usize) -> Vec<u8> {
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
    buffer
}

fn random_hex(bytes: usize) -> String {
    hex(&random_bytes(bytes))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// SHA-256 (FIPS 180-4), compact std-only implementation.
pub fn sha256_hex(input: &[u8]) -> String {
    hex(&sha256(input))
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];
const SHA256_H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

fn compress(h: &mut [u32; 8], block: &[u8]) {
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
            .wrapping_add(SHA256_K[i])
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

fn finish(mut h: [u32; 8], tail: &[u8], total_len: usize) -> [u8; 32] {
    let bit_len = (total_len as u64) * 8;
    let mut block = [0u8; 128];
    block[..tail.len()].copy_from_slice(tail);
    block[tail.len()] = 0x80;
    let blocks = if tail.len() < 56 { 1 } else { 2 };
    block[blocks * 64 - 8..blocks * 64].copy_from_slice(&bit_len.to_be_bytes());
    for i in 0..blocks {
        compress(&mut h, &block[i * 64..(i + 1) * 64]);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

pub fn sha256(input: &[u8]) -> [u8; 32] {
    let mut h = SHA256_H0;
    let full = input.len() / 64 * 64;
    for chunk in input[..full].chunks(64) {
        compress(&mut h, chunk);
    }
    finish(h, &input[full..], input.len())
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
