//! Ollama provider: local models, localhost only.
//!
//! Ollama speaks the OpenAI-compatible API at `/v1`, so this reuses
//! that adapter's request/response mapping with no API key. The one
//! rule that matters: non-loopback URLs are rejected by default, so
//! prompts and code never leave the machine by accident. 127.0.0.1
//! works; a public IP is blocked before any request is made.

use crate::error::{Error, Result};
use crate::http_client::{self, Request};
use crate::provider::{normalize_error, ChatRequest, ChatResponse, Health, Provider};
use crate::providers::openai_compat::OpenAiCompat;

// ============================ SETTINGS ============================
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:11434/v1";
pub const DEFAULT_MODEL: &str = "llama3.1";
// Non-loopback endpoints stay blocked unless a maintainer flips this.
pub const ALLOW_REMOTE: bool = false;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Ollama {
    base_url: String,
    inner: OpenAiCompat,
}

impl Ollama {
    pub fn new(base_url: &str, model: &str) -> Result<Ollama> {
        if !ALLOW_REMOTE && !is_loopback_url(base_url) {
            return Err(Error::Denied(format!(
                "ollama endpoint must be loopback, got {base_url}"
            )));
        }
        Ok(Ollama {
            base_url: base_url.trim_end_matches('/').to_string(),
            inner: OpenAiCompat::new("ollama", base_url, model, "OLLAMA_UNUSED_KEY"),
        })
    }

    pub fn local(model: &str) -> Result<Ollama> {
        Ollama::new(DEFAULT_BASE_URL, model)
    }
}

impl Default for Ollama {
    fn default() -> Ollama {
        Ollama {
            base_url: DEFAULT_BASE_URL.to_string(),
            inner: OpenAiCompat::new(
                "ollama",
                DEFAULT_BASE_URL,
                DEFAULT_MODEL,
                "OLLAMA_UNUSED_KEY",
            ),
        }
    }
}

impl Provider for Ollama {
    fn name(&self) -> &str {
        "ollama"
    }

    fn chat(&mut self, request: &ChatRequest) -> Result<ChatResponse> {
        // No auth header: a local server needs no key.
        let response = http_client::send(&Request {
            method: "POST".into(),
            url: self.inner.endpoint(),
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: Some(self.inner.build_body(request)?),
        })?;
        if !(200..=299).contains(&response.status) {
            return Err(normalize_error("ollama", response.status, &response.body));
        }
        self.inner.parse_response(&response.body)
    }

    fn health(&mut self) -> Health {
        match http_client::send(&Request {
            method: "GET".into(),
            url: format!("{}/models", self.base_url),
            headers: Vec::new(),
            body: None,
        }) {
            Ok(response) if (200..=299).contains(&response.status) => Health::Ok,
            Ok(_) => Health::Degraded,
            Err(_) => Health::Down,
        }
    }
}

/// True only for localhost, 127.0.0.0/8, or ::1, http or https.
pub fn is_loopback_url(url: &str) -> bool {
    let rest = match url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    {
        Some(rest) => rest,
        None => return false,
    };
    let authority = rest.split('/').next().unwrap_or("");
    // Strip any userinfo; it never makes a remote host local.
    let host_port = authority.rsplit('@').next().unwrap_or("");
    let host = if let Some(stripped) = host_port.strip_prefix('[') {
        stripped.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    let host = host.to_ascii_lowercase();
    host == "localhost" || host == "::1" || is_loopback_ipv4(&host)
}

fn is_loopback_ipv4(host: &str) -> bool {
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts[0] == "127"
        && parts
            .iter()
            .all(|part| part.parse::<u8>().is_ok() && !part.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_urls_accepted() {
        for url in [
            "http://127.0.0.1:11434/v1",
            "http://127.5.0.9:11434",
            "http://localhost:11434/v1",
            "http://[::1]:11434/v1",
        ] {
            assert!(is_loopback_url(url), "rejected {url}");
            assert!(Ollama::new(url, "llama3.1").is_ok());
        }
        assert!(Ollama::local("llama3.1").is_ok());
    }

    #[test]
    fn public_and_remote_urls_rejected() {
        for url in [
            "http://8.8.8.8:11434/v1",
            "https://example.com/v1",
            "http://192.168.1.10:11434",
            "http://10.0.0.5:11434",
            "http://127.0.0.1.evil.com:11434",
            "http://user@8.8.8.8:11434",
            "ftp://127.0.0.1:11434",
        ] {
            assert!(!is_loopback_url(url), "accepted {url}");
            assert!(matches!(
                Ollama::new(url, "llama3.1"),
                Err(Error::Denied(_))
            ));
        }
    }
}
