//! Security and cache headers for every response.
//!
//! The embedded UI receives an ETag (revalidate, 304 when fresh);
//! API responses receive `Cache-Control: no-store`. Everything
//! gets a strict CSP, nosniff, frame denial, and no-referrer.

use crate::critic::action_hash;
use crate::server::{Request, Response};

// ============================ SETTINGS ============================
pub const CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; \
style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
frame-ancestors 'none'; base-uri 'none'; form-action 'self'";
// ==================================================================

pub fn etag(body: &str) -> String {
    format!("\"{:016x}\"", action_hash(body))
}

/// Apply headers in place. Returns true when the client copy is
/// fresh and the caller should answer 304 with an empty body.
pub fn apply(request: &Request, path: &str, response: &mut Response) -> bool {
    let headers = &mut response.headers;
    headers.push(("Content-Security-Policy".into(), CSP.into()));
    headers.push(("X-Content-Type-Options".into(), "nosniff".into()));
    headers.push(("X-Frame-Options".into(), "DENY".into()));
    headers.push(("Referrer-Policy".into(), "no-referrer".into()));
    if path.starts_with("/api/") {
        if !headers.iter().any(|(name, _)| name == "Cache-Control") {
            headers.push(("Cache-Control".into(), "no-store".into()));
        }
        return false;
    }
    let tag = etag(&response.body);
    headers.push(("ETag".into(), tag.clone()));
    headers.push(("Cache-Control".into(), "no-cache".into()));
    request
        .header("if-none-match")
        .map(|value| value.trim() == tag)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(etag_value: Option<&str>) -> Request {
        Request {
            method: "GET".into(),
            path: "/".into(),
            headers: etag_value
                .map(|value| vec![("If-None-Match".into(), value.into())])
                .unwrap_or_default(),
            body: String::new(),
        }
    }

    #[test]
    fn ui_gets_etag_api_gets_no_store() {
        let mut ui = Response::text(200, "<html>ui</html>");
        assert!(!apply(&request(None), "/", &mut ui));
        let tag = ui
            .headers
            .iter()
            .find(|(name, _)| name == "ETag")
            .map(|(_, value)| value.clone());
        assert!(tag.is_some());
        let mut again = Response::text(200, "<html>ui</html>");
        assert!(apply(&request(tag.as_deref()), "/", &mut again));

        let mut api = Response::json(200, "{}".into());
        assert!(!apply(&request(None), "/api/health", &mut api));
        assert!(api
            .headers
            .iter()
            .any(|(name, value)| name == "Cache-Control" && value == "no-store"));
        assert!(api
            .headers
            .iter()
            .any(|(name, _)| name == "Content-Security-Policy"));
    }
}
