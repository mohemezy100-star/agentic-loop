//! The one shared redactor for every surface: tool output, errors,
//! memory, prompts, gate records, STATE.md, and local state.
//! A secret masked in one surface is masked in all of them.

pub const MASK: &str = "[REDACTED]";

/// Remove secret-looking values. One shared redactor for every
/// return, write, memory, gate, handoff, and state surface.
pub fn redact(text: &str) -> String {
    redact_counted(text).0
}

/// Finding counts by pattern category, from the same pattern
/// code that redacts. Counts only: never secret values.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScanCounts {
    pub private_key: usize,
    pub authorization_header: usize,
    pub encoded_labeled: usize,
    pub assignment: usize,
    pub url_credential: usize,
    pub split_secret: usize,
    pub known_prefix: usize,
    pub jwt: usize,
    pub bearer_token: usize,
}

impl ScanCounts {
    pub fn total(&self) -> usize {
        self.private_key
            + self.authorization_header
            + self.encoded_labeled
            + self.assignment
            + self.url_credential
            + self.split_secret
            + self.known_prefix
            + self.jwt
            + self.bearer_token
    }

    /// Non-zero (category, count) pairs in a stable order.
    pub fn categories(&self) -> Vec<(&'static str, usize)> {
        [
            ("private_key", self.private_key),
            ("authorization_header", self.authorization_header),
            ("encoded_labeled", self.encoded_labeled),
            ("assignment", self.assignment),
            ("url_credential", self.url_credential),
            ("split_secret", self.split_secret),
            ("known_prefix", self.known_prefix),
            ("jwt", self.jwt),
            ("bearer_token", self.bearer_token),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .collect()
    }
}

/// Count secret-pattern findings without returning any part of
/// the matched values. Shares every pattern definition with
/// `redact`; there is no second scanner pattern list.
pub fn scan(text: &str) -> ScanCounts {
    redact_counted(text).1
}

fn redact_counted(text: &str) -> (String, ScanCounts) {
    let mut counts = ScanCounts::default();
    let (out, n) = redact_private_keys(text);
    counts.private_key = n;
    let (out, n) = redact_headers(&out);
    counts.authorization_header = n;
    let (out, n) = redact_encoded_labeled(&out);
    counts.encoded_labeled = n;
    let (out, n) = redact_assignments(&out);
    counts.assignment = n;
    let (out, n) = redact_url_credentials(&out);
    counts.url_credential = n;
    let (out, n) = redact_split(&out);
    counts.split_secret = n;
    let (out, prefixed) = redact_prefixed(&out);
    counts.known_prefix = prefixed.0;
    counts.jwt = prefixed.1;
    counts.bearer_token = prefixed.2;
    (out, counts)
}

const HEADER_NAMES: [&str; 6] = [
    "authorization",
    "x-api-key",
    "api-key",
    "set-cookie",
    "cookie",
    "proxy-authorization",
];

fn redact_headers(text: &str) -> (String, usize) {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut i = 0;
    while i < text.len() {
        let mut matched = false;
        for header in HEADER_NAMES {
            if !lower[i..].starts_with(header) {
                continue;
            }
            let before_ok = i == 0
                || !matches!(bytes[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_');
            let mut j = i + header.len();
            while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if before_ok && j < text.len() && bytes[j] == b':' {
                j += 1;
                while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                let value_start = j;
                while j < text.len() && !matches!(bytes[j], b'\n' | b'\r' | b'"') {
                    j += 1;
                }
                if j > value_start {
                    out.push_str(&text[i..value_start]);
                    // Preserve an auth scheme word, mask only the credential.
                    let value = &text[value_start..j];
                    let scheme = value
                        .split_whitespace()
                        .next()
                        .filter(|word| {
                            word.eq_ignore_ascii_case("bearer")
                                || word.eq_ignore_ascii_case("basic")
                        })
                        .map(|word| format!("{word} "))
                        .unwrap_or_default();
                    out.push_str(&scheme);
                    out.push_str(MASK);
                    count += 1;
                    i = j;
                    matched = true;
                    break;
                }
            }
        }
        if !matched {
            let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    (out, count)
}

fn redact_private_keys(text: &str) -> (String, usize) {
    let mut out = text.to_string();
    let mut count = 0;
    while let Some(start) = out.find("-----BEGIN") {
        if let Some(rel) = out[start..].find("PRIVATE KEY-----") {
            let end_marker = start + rel + "PRIVATE KEY-----".len();
            let end = out[end_marker..]
                .find("-----END")
                .map(|i| {
                    let e = end_marker + i;
                    out[e..]
                        .find("-----")
                        .map(|j| e + j + 5)
                        .unwrap_or(out.len())
                })
                .unwrap_or(out.len());
            out.replace_range(start..end, "[REDACTED]");
            count += 1;
        } else {
            break;
        }
    }
    (out, count)
}

const ASSIGN_KEYS: [&str; 20] = [
    "x-api-key",
    "client_secret",
    "access_token",
    "refresh_token",
    "auth_token",
    "private_key",
    "password",
    "passwd",
    "api_key",
    "api-key",
    "apikey",
    "secret",
    "token",
    "cookie",
    "session",
    "pwd",
    "authorization",
    "set-cookie",
    "bearer",
    "basic",
];

fn redact_assignments(text: &str) -> (String, usize) {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut i = 0;
    while i < text.len() {
        let mut matched = false;
        for key in ASSIGN_KEYS {
            if lower[i..].starts_with(key) {
                let before_ok = i == 0
                    || !matches!(bytes[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_');
                // "token count" / "password" with no value: no separator follows.
                let mut j = i + key.len();
                // Optional closing quote (JSON key), spaces, separator, spaces, opening quote.
                if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    j += 1;
                }
                while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                    j += 1;
                }
                if before_ok && j < text.len() && (bytes[j] == b'=' || bytes[j] == b':') {
                    j += 1;
                    while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                        j += 1;
                    }
                    let quote = if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                        let q = bytes[j];
                        j += 1;
                        Some(q)
                    } else {
                        None
                    };
                    let value_start = j;
                    while j < text.len()
                        && !matches!(
                            bytes[j],
                            b' ' | b'\t' | b'\n' | b'\r' | b',' | b'}' | b']' | b';' | b'"' | b'\''
                        )
                    {
                        j += 1;
                    }
                    let value = &text[value_start..j];
                    // Bare token=: only credential-length,
                    // non-numeric values; token_count etc. never
                    // reach here (no separator after the key).
                    // Idempotence: already-masked value stays.
                    let already_masked = value == "[REDACTED" && j < text.len() && bytes[j] == b']';
                    let token_ok = !already_masked
                        && (key != "token"
                            || (value.len() >= 12 && !value.chars().all(|c| c.is_ascii_digit())));
                    if j > value_start && token_ok {
                        out.push_str(&text[i..value_start]);
                        out.push_str("[REDACTED]");
                        count += 1;
                        if let Some(q) = quote {
                            out.push(q as char);
                            if j < text.len() && bytes[j] == q {
                                j += 1;
                            }
                        }
                        i = j;
                        matched = true;
                        break;
                    }
                }
            }
        }
        if !matched {
            let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    (out, count)
}

fn redact_url_credentials(text: &str) -> (String, usize) {
    let mut out = text.to_string();
    let mut count = 0;
    let mut search = 0;
    while let Some(rel) = out[search..].find("://") {
        let auth_start = search + rel + 3;
        let rest = &out[auth_start..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        let authority = &rest[..end];
        if let Some(at) = authority.rfind('@') {
            if let Some(colon) = authority[..at].find(':') {
                let cut = auth_start + colon + 1;
                let at_abs = auth_start + at;
                out.replace_range(cut..at_abs, "[REDACTED]");
                count += 1;
                search = cut + "[REDACTED]".len();
                continue;
            }
        }
        search = auth_start + end.max(1);
    }
    (out, count)
}

// (prefix, minimum total token length) thresholds prevent
// redacting short normal words that share a prefix. Shared by
// the prefixed redactor and split-secret detection.
const PREFIXES: [(&str, usize); 18] = [
    ("sk-proj-", 28),
    ("github_pat_", 30),
    ("glpat-", 26),
    ("npm_", 20),
    ("sk-", 23),
    ("ghp_", 40),
    ("gho_", 40),
    ("ghu_", 40),
    ("ghs_", 40),
    ("ghr_", 40),
    ("AIza", 35),
    ("AKIA", 20),
    ("ASIA", 20),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("xoxa-", 20),
    ("xoxr-", 20),
    ("xoxs-", 20),
];

fn redact_prefixed(text: &str) -> (String, (usize, usize, usize)) {
    let mut out = String::with_capacity(text.len());
    let mut counts = (0usize, 0usize, 0usize);
    let mut after_bearer = false;
    for token in text.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim();
        if after_bearer && !trimmed.is_empty() && trimmed != MASK {
            let trailing: String = token.chars().filter(|c| c.is_whitespace()).collect();
            out.push_str("[REDACTED]");
            counts.2 += 1;
            out.push_str(&trailing);
            after_bearer = false;
            continue;
        }
        after_bearer = trimmed.eq_ignore_ascii_case("bearer");
        // JWT: three base64url segments, first starting eyJ.
        let core = trimmed.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']'));
        if core.starts_with("eyJ") && core.matches('.').count() == 2 && core.len() > 20 {
            out.push_str(&token.replace(core, "[REDACTED]"));
            counts.1 += 1;
            continue;
        }
        let mut replaced = None;
        for (prefix, min_len) in PREFIXES {
            if let Some(pos) = token.find(prefix) {
                let tail = &token[pos..];
                let secret_len = tail
                    .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
                    .unwrap_or(tail.len());
                if secret_len >= min_len {
                    counts.0 += 1;
                    replaced = Some(format!(
                        "{}[REDACTED]{}",
                        &token[..pos],
                        &tail[secret_len..]
                    ));
                    break;
                }
            }
        }
        out.push_str(replaced.as_deref().unwrap_or(token));
    }
    (out, counts)
}

// Credential-field labels for encoded values: the assignment
// keys plus credential-field names the assignment stage does
// not cover. Encoded detection fires only in this labeled
// context, never on unlabeled blobs, hashes, or UUIDs.
const ENCODED_EXTRA_KEYS: [&str; 8] = [
    "encryption_key",
    "signing_key",
    "session_key",
    "access_key",
    "secret_key",
    "credentials",
    "credential",
    "auth",
];

fn is_uuid(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    parts.len() == 5
        && [8, 4, 4, 4, 12]
            .iter()
            .zip(&parts)
            .all(|(len, part)| part.len() == *len && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Base64/base64url/hex shape, without entropy scoring: a
/// minimum length, the encoding charset, and a letter+digit
/// mix. Plain words, numbers, and UUIDs are not encoded
/// secrets by shape alone.
fn encoded_shape(value: &str) -> bool {
    if value.len() < 20 || value == MASK || is_uuid(value) {
        return false;
    }
    if value.chars().all(|c| c.is_ascii_hexdigit()) {
        return value.len() >= 32;
    }
    let charset_ok = value
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'));
    let has_digit = value.chars().any(|c| c.is_ascii_digit());
    let has_letter = value.chars().any(|c| c.is_ascii_alphabetic());
    let mixed_case = value.chars().any(|c| c.is_ascii_lowercase())
        && value.chars().any(|c| c.is_ascii_uppercase());
    let encoding_marks = value
        .chars()
        .any(|c| matches!(c, '+' | '/' | '=' | '-' | '_'));
    charset_ok && has_digit && has_letter && (mixed_case || encoding_marks)
}

fn redact_encoded_labeled(text: &str) -> (String, usize) {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut keys: Vec<&str> = ENCODED_EXTRA_KEYS.to_vec();
    keys.extend(ASSIGN_KEYS);
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut i = 0;
    while i < text.len() {
        let mut matched = false;
        for key in &keys {
            if !lower[i..].starts_with(key) {
                continue;
            }
            let before_ok =
                i == 0 || !matches!(bytes[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_');
            let mut j = i + key.len();
            if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                j += 1;
            }
            while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            if !before_ok || j >= text.len() || (bytes[j] != b'=' && bytes[j] != b':') {
                continue;
            }
            j += 1;
            while j < text.len() && (bytes[j] == b' ' || bytes[j] == b'\t') {
                j += 1;
            }
            let quote = if j < text.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let q = bytes[j];
                j += 1;
                Some(q)
            } else {
                None
            };
            let value_start = j;
            while j < text.len()
                && (bytes[j].is_ascii_alphanumeric()
                    || matches!(bytes[j], b'+' | b'/' | b'=' | b'-' | b'_'))
            {
                j += 1;
            }
            if encoded_shape(&text[value_start..j]) {
                out.push_str(&text[i..value_start]);
                out.push_str(MASK);
                count += 1;
                if let Some(q) = quote {
                    out.push(q as char);
                    if j < text.len() && bytes[j] == q {
                        j += 1;
                    }
                }
                i = j;
                matched = true;
                break;
            }
        }
        if !matched {
            let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[i..i + ch_len]);
            i += ch_len;
        }
    }
    (out, count)
}

/// Separator between split fragments: optional quote, spaces,
/// then a newline or a `+` concatenation (either may be
/// surrounded by spaces/quotes), then the continuation.
/// Returns the continuation start, or None when the gap is
/// plain spacing between ordinary words.
fn split_separator(text: &str, mut j: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut joined = false;
    let mut seen_newline = false;
    while j < text.len() {
        match bytes[j] {
            b' ' | b'\t' | b'\r' | b'"' | b'\'' => j += 1,
            b'\n' => {
                if seen_newline {
                    return None;
                }
                seen_newline = true;
                joined = true;
                j += 1;
            }
            b'+' => {
                joined = true;
                j += 1;
            }
            _ => break,
        }
    }
    if joined {
        Some(j)
    } else {
        None
    }
}

fn token_run(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut j = start;
    while j < text.len() && (bytes[j].is_ascii_alphanumeric() || matches!(bytes[j], b'-' | b'_')) {
        j += 1;
    }
    j
}

/// Split secrets: a known-prefix fragment (the whole prefix
/// plus a short tail, or a partial prefix) continued on the
/// next line or through simple string concatenation. Both
/// fragments are one finding. Short fragments and ordinary
/// identifiers are not flagged: the joined length must reach
/// the same minimum the prefixed stage requires.
fn redact_split(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (prefix, min_len) in PREFIXES {
        // Fragment forms: the full prefix, and partial prefixes
        // of at least 4 chars that the continuation completes.
        let mut fragments: Vec<(&str, &str)> = vec![(prefix, "")];
        for cut in 4..prefix.len() {
            fragments.push((&prefix[..cut], &prefix[cut..]));
        }
        for (fragment, completion) in fragments {
            let mut search = 0;
            while let Some(rel) = text[search..].find(fragment) {
                let start = search + rel;
                search = start + fragment.len();
                let before_ok = start == 0
                    || !matches!(
                        bytes[start - 1],
                        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-'
                    );
                if !before_ok {
                    continue;
                }
                let frag_end = token_run(text, start);
                let frag_len = frag_end - start;
                // A fragment already at full secret length is
                // the prefixed stage's finding, not a split.
                if frag_len >= min_len {
                    continue;
                }
                let Some(cont_start) = split_separator(text, frag_end) else {
                    continue;
                };
                if !completion.is_empty() && !text[cont_start..].starts_with(completion) {
                    continue;
                }
                let cont_end = token_run(text, cont_start);
                let cont_len = cont_end - cont_start;
                // Ordinary identifiers (npm_install followed by
                // another identifier line) are not split secrets:
                // an underscore-joined fragment tail or
                // continuation reads as a name, not a credential.
                let tail = &text[start + fragment.len()..frag_end];
                let cont_tail = &text[cont_start + completion.len()..cont_end];
                if tail.contains('_') || cont_tail.contains('_') {
                    continue;
                }
                if cont_len >= 8 && frag_len + cont_len >= min_len {
                    spans.push((start, cont_end));
                }
            }
        }
    }
    if spans.is_empty() {
        return (text.to_string(), 0);
    }
    spans.sort_unstable();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.0 < last.1 => last.1 = last.1.max(span.1),
            _ => merged.push(span),
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (start, end) in &merged {
        out.push_str(&text[cursor..*start]);
        out.push_str(MASK);
        cursor = *end;
    }
    out.push_str(&text[cursor..]);
    (out, merged.len())
}

pub fn contains_secret(text: &str) -> bool {
    redact(text) != text
}

pub fn contains_private_key(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    upper.contains("PRIVATE KEY-----") && upper.contains("-----BEGIN")
}
