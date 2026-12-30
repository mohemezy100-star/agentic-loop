//! Parse Server-Sent Events incrementally from arbitrary chunks.
//!
//! Network chunks split anywhere: mid-line, mid-event, even inside a
//! multi-byte UTF-8 character. So the parser buffers raw bytes and
//! only decodes an event once its blank-line terminator arrived. A
//! token split across 3 chunks is emitted once, complete.

use crate::error::{Error, Result};

// ============================ SETTINGS ============================
// Maximum size of one event, terminator included: 256 KB.
pub const MAX_EVENT_BYTES: usize = 256 * 1024;
// ==================================================================

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    /// `event:` field, default "message".
    pub name: String,
    /// `data:` lines joined with '\n'.
    pub data: String,
    pub id: Option<String>,
    pub retry_ms: Option<u64>,
}

#[derive(Debug, Default)]
pub struct Parser {
    buffer: Vec<u8>,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one chunk; returns every event completed by it.
    pub fn feed(&mut self, chunk: &[u8]) -> Result<Vec<Event>> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        while let Some((end, terminator_len)) = find_terminator(&self.buffer) {
            if end + terminator_len > MAX_EVENT_BYTES {
                self.buffer.clear();
                return Err(Error::Invalid("SSE event exceeds 256 KB".into()));
            }
            let raw: Vec<u8> = self.buffer.drain(..end + terminator_len).collect();
            if let Some(event) = parse_event(&raw[..end])? {
                events.push(event);
            }
        }
        if self.buffer.len() > MAX_EVENT_BYTES {
            self.buffer.clear();
            return Err(Error::Invalid("SSE event exceeds 256 KB".into()));
        }
        Ok(events)
    }

    /// Bytes still buffered (an incomplete event).
    pub fn pending(&self) -> usize {
        self.buffer.len()
    }
}

/// Find a blank line: "\n\n" or "\r\n\r\n". Returns (event end,
/// terminator length). A trailing "\r" alone is not decided yet,
/// because the next chunk may start with "\n".
fn find_terminator(buffer: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;
    while index < buffer.len() {
        if buffer[index] == b'\n' {
            if buffer.get(index + 1) == Some(&b'\n') {
                return Some((index, 2));
            }
            if buffer.get(index + 1) == Some(&b'\r') && buffer.get(index + 2) == Some(&b'\n') {
                return Some((index, 3));
            }
        }
        index += 1;
    }
    None
}

fn parse_event(raw: &[u8]) -> Result<Option<Event>> {
    let text = std::str::from_utf8(raw)
        .map_err(|_| Error::Invalid("SSE event is not valid UTF-8".into()))?;
    let mut event = Event {
        name: "message".into(),
        ..Event::default()
    };
    let mut data_lines: Vec<&str> = Vec::new();
    for line in text.lines().map(|line| line.trim_end_matches('\r')) {
        if line.starts_with(':') {
            continue; // comment / heartbeat
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "event" => event.name = value.to_string(),
            "data" => data_lines.push(value),
            "id" if !value.contains('\0') => event.id = Some(value.to_string()),
            "retry" => event.retry_ms = value.parse().ok(),
            _ => {}
        }
    }
    if data_lines.is_empty() && event.name == "message" && event.id.is_none() {
        return Ok(None);
    }
    event.data = data_lines.join("\n");
    Ok(Some(event))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_split_across_three_chunks_emitted_once() {
        let mut parser = Parser::new();
        assert!(parser.feed(b"event: token\ndata: hel").is_ok());
        let first = parser.feed(b"lo wor");
        assert!(matches!(first, Ok(ref events) if events.is_empty()));
        let done = parser.feed(b"ld\n\n");
        assert!(done.is_ok());
        if let Ok(events) = done {
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].name, "token");
            assert_eq!(events[0].data, "hello world");
        }
    }

    #[test]
    fn partial_utf8_waits_for_completion() {
        let text = "data: سلام\n\n";
        let bytes = text.as_bytes();
        // Split inside the first Arabic character (2 bytes).
        let split = "data: ".len() + 1;
        let mut parser = Parser::new();
        let first = parser.feed(&bytes[..split]);
        assert!(matches!(first, Ok(ref events) if events.is_empty()));
        let done = parser.feed(&bytes[split..]);
        assert!(done.is_ok());
        if let Ok(events) = done {
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].data, "سلام");
        }
    }

    #[test]
    fn crlf_comments_multiline_and_fields() {
        let mut parser = Parser::new();
        let done = parser.feed(
            b": heartbeat\r\nid: 7\r\nevent: update\r\ndata: line1\r\ndata: line2\r\nretry: 3000\r\n\r\n",
        );
        assert!(done.is_ok());
        if let Ok(events) = done {
            assert_eq!(events.len(), 1);
            assert_eq!(events[0].data, "line1\nline2");
            assert_eq!(events[0].id.as_deref(), Some("7"));
            assert_eq!(events[0].retry_ms, Some(3000));
        }
    }

    #[test]
    fn oversize_event_is_rejected() {
        let mut parser = Parser::new();
        let big = vec![b'x'; MAX_EVENT_BYTES + 1];
        assert!(parser.feed(&big).is_err());
        assert_eq!(parser.pending(), 0);
    }
}
