//! The one shared redactor for every surface: tool output, errors,
//! memory, prompts, gate records, STATE.md, and local state.
//! A secret masked in one surface is masked in all of them.

pub const MASK: &str = "[REDACTED]";

/// Remove secret-looking values. One shared redactor for every
/// return, write, memory, gate, handoff, and state surface.
pub fn redact(text: &str) -> String {
    let mut out = redact_private_keys(text);
    out = redact_headers(&out);
    out = redact_assignments(&out);
    out = redact_url_credentials(&out);
    out = redact_prefixed(&out);
    out
}

const HEADER_NAMES: [&str; 6] = [
    "authorization",
    "x-api-key",
    "api-key",
    "set-cookie",
    "cookie",
    "proxy-authorization",
];

fn redact_headers(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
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
    out
}

fn redact_private_keys(text: &str) -> String {
    let mut out = text.to_string();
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
        } else {
            break;
        }
    }
    out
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

fn redact_assignments(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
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
    out
}

fn redact_url_credentials(text: &str) -> String {
    let mut out = text.to_string();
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
                search = cut + "[REDACTED]".len();
                continue;
            }
        }
        search = auth_start + end.max(1);
    }
    out
}

fn redact_prefixed(text: &str) -> String {
    // (prefix, minimum total token length) thresholds prevent
    // redacting short normal words that share a prefix.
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
    let mut out = String::with_capacity(text.len());
    let mut after_bearer = false;
    for token in text.split_inclusive(char::is_whitespace) {
        let trimmed = token.trim();
        if after_bearer && !trimmed.is_empty() {
            let trailing: String = token.chars().filter(|c| c.is_whitespace()).collect();
            out.push_str("[REDACTED]");
            out.push_str(&trailing);
            after_bearer = false;
            continue;
        }
        after_bearer = trimmed.eq_ignore_ascii_case("bearer");
        // JWT: three base64url segments, first starting eyJ.
        let core = trimmed.trim_matches(|c| matches!(c, '"' | '\'' | ',' | ';' | ')' | ']'));
        if core.starts_with("eyJ") && core.matches('.').count() == 2 && core.len() > 20 {
            out.push_str(&token.replace(core, "[REDACTED]"));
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
    out
}

pub fn contains_secret(text: &str) -> bool {
    redact(text) != text
}

pub fn contains_private_key(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    upper.contains("PRIVATE KEY-----") && upper.contains("-----BEGIN")
}
