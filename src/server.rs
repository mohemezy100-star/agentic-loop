//! Bounded threaded HTTP/1.1 server on `TcpListener`.
//!
//! At most 32 workers run at once (extra connections get 503),
//! request bodies cap at 2 MB, and every socket times out after
//! 10 seconds — so one slow client cannot block all requests: the
//! health route still responds while another client stalls.
//! Binds 127.0.0.1 only; this is a local UI server, never public.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::error::Result;

// ============================ SETTINGS ============================
pub const MAX_WORKERS: usize = crate::limits::MAX_WORKERS;
pub const MAX_BODY_BYTES: usize = crate::limits::MAX_REQUEST_BYTES;
pub const TIMEOUT_SECS: u64 = 10;
const MAX_HEADER_BYTES: usize = 16 * 1024;
// ==================================================================

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: String,
    pub headers: Vec<(String, String)>,
    /// Live SSE frames after the initial body; None = plain response.
    pub stream: Option<std::sync::mpsc::Receiver<String>>,
}

impl Response {
    pub fn text(status: u16, body: &str) -> Response {
        Response {
            status,
            content_type: "text/plain; charset=utf-8".into(),
            body: body.to_string(),
            headers: Vec::new(),
            stream: None,
        }
    }
    pub fn json(status: u16, body: String) -> Response {
        Response {
            status,
            content_type: "application/json".into(),
            body,
            headers: Vec::new(),
            stream: None,
        }
    }
}

pub type Handler = Arc<dyn Fn(&Request) -> Response + Send + Sync>;

pub struct Server {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
}

impl Server {
    /// Bind 127.0.0.1:`port` (0 = ephemeral, for tests) and serve
    /// in a background thread until `shutdown` is called.
    pub fn start(port: u16, handler: Handler) -> Result<Server> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let shutdown = Arc::new(AtomicBool::new(false));
        let active = Arc::new(AtomicUsize::new(0));
        let server = Server {
            addr,
            shutdown: Arc::clone(&shutdown),
            active: Arc::clone(&active),
        };
        std::thread::spawn(move || {
            while !shutdown.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if active.load(Ordering::SeqCst) >= MAX_WORKERS {
                            let mut stream = stream;
                            let _ = write_response(
                                &mut stream,
                                Response::text(503, "server busy"),
                                &shutdown,
                            );
                            continue;
                        }
                        active.fetch_add(1, Ordering::SeqCst);
                        let handler = Arc::clone(&handler);
                        let active = Arc::clone(&active);
                        let shutdown = Arc::clone(&shutdown);
                        std::thread::spawn(move || {
                            handle_connection(stream, &handler, &shutdown);
                            active.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(server)
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn active_workers(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    /// Cancel: stop accepting and release workers within
    /// 1 second (workers poll this flag while reading).
    pub fn shutdown(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        let deadline = std::time::Instant::now() + Duration::from_secs(1);
        while self.active.load(Ordering::SeqCst) > 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn handle_connection(mut stream: TcpStream, handler: &Handler, shutdown: &AtomicBool) {
    // Short read slices so cancellation releases the worker
    // within 1 second instead of after the full timeout.
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(TIMEOUT_SECS)));
    let response = match read_request(&mut stream, shutdown) {
        Ok(request) => handler(&request),
        Err(status) => Response::text(status, "bad request"),
    };
    let _ = write_response(&mut stream, response, shutdown);
}

/// Parse one HTTP/1.1 request. Err(status) on any violation.
fn read_request(
    stream: &mut TcpStream,
    shutdown: &AtomicBool,
) -> std::result::Result<Request, u16> {
    let deadline = std::time::Instant::now() + Duration::from_secs(TIMEOUT_SECS);
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        if let Some(pos) = find(&buffer, b"\r\n\r\n") {
            break pos + 4;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(431);
        }
        let read = read_slice(stream, &mut chunk, shutdown, deadline)?;
        if read == 0 {
            return Err(400);
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&buffer[..header_end]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().ok_or(400u16)?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().ok_or(400u16)?.to_string();
    let path = parts.next().ok_or(400u16)?.to_string();
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "DELETE") || !path.starts_with('/') {
        return Err(400);
    }
    let mut headers = Vec::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim().to_string();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.parse().map_err(|_| 400u16)?;
            }
            headers.push((name.trim().to_string(), value));
        }
    }
    if content_length > MAX_BODY_BYTES {
        return Err(413);
    }
    let mut body = buffer[header_end..].to_vec();
    while body.len() < content_length {
        let read = read_slice(stream, &mut chunk, shutdown, deadline)?;
        if read == 0 {
            return Err(400);
        }
        body.extend_from_slice(&chunk[..read]);
        if body.len() > MAX_BODY_BYTES {
            return Err(413);
        }
    }
    body.truncate(content_length);
    Ok(Request {
        method,
        path,
        headers,
        body: String::from_utf8_lossy(&body).to_string(),
    })
}

fn read_slice(
    stream: &mut TcpStream,
    chunk: &mut [u8],
    shutdown: &AtomicBool,
    deadline: std::time::Instant,
) -> std::result::Result<usize, u16> {
    loop {
        if shutdown.load(Ordering::SeqCst) || std::time::Instant::now() > deadline {
            return Err(408);
        }
        match stream.read(chunk) {
            Ok(read) => return Ok(read),
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => return Err(408),
        }
    }
}

fn write_response(
    stream: &mut TcpStream,
    mut response: Response,
    shutdown: &AtomicBool,
) -> std::io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let length = if response.stream.is_some() {
        String::new()
    } else {
        format!("Content-Length: {}\r\n", response.body.len())
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\n{}Connection: close\r\n",
        response.status, reason, response.content_type, length
    );
    for (name, value) in &response.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(response.body.as_bytes())?;
    stream.flush()?;
    if let Some(receiver) = response.stream.take() {
        // SSE: flushed frames, heartbeat every 15s, write timeout
        // already set; exit on disconnect or server shutdown.
        loop {
            if shutdown.load(Ordering::SeqCst) {
                break;
            }
            match receiver.recv_timeout(Duration::from_secs(crate::events::HEARTBEAT_SECS)) {
                Ok(frame) => {
                    if frame.is_empty() {
                        continue;
                    }
                    stream.write_all(frame.as_bytes())?;
                    stream.flush()?;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    stream.write_all(crate::events::heartbeat_sse().as_bytes())?;
                    stream.flush()?;
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }
    Ok(())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn health_handler() -> Handler {
        Arc::new(|request: &Request| {
            if request.path == "/health" {
                Response::text(200, "ok")
            } else {
                Response::text(404, "not found")
            }
        })
    }

    fn get(addr: SocketAddr, path: &str) -> String {
        let mut stream = TcpStream::connect(addr).unwrap_or_else(|_| {
            TcpStream::connect(addr).unwrap_or_else(|e| panic!("connect: {e}"))
        });
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let _ = stream.write_all(request.as_bytes());
        let mut reply = String::new();
        let _ = stream.read_to_string(&mut reply);
        reply
    }

    #[test]
    fn health_responds_while_slow_client_stalls() {
        let server = Server::start(0, health_handler());
        assert!(server.is_ok());
        if let Ok(server) = server {
            // Slow client: connects and sends a partial request.
            let mut slow = TcpStream::connect(server.addr());
            assert!(slow.is_ok());
            if let Ok(slow) = &mut slow {
                let _ = slow.write_all(b"GET /health HTTP/1.1\r\nHost: x");
            }
            let reply = get(server.addr(), "/health");
            assert!(reply.contains("200"), "health blocked: {reply}");
            assert!(reply.contains("ok"));
            assert_eq!(MAX_WORKERS, 32);
            assert_eq!(TIMEOUT_SECS, 10);
            server.shutdown();
        }
    }

    #[test]
    fn oversize_body_rejected() {
        let server = Server::start(0, health_handler());
        assert!(server.is_ok());
        if let Ok(server) = server {
            let mut stream = TcpStream::connect(server.addr());
            assert!(stream.is_ok());
            if let Ok(stream) = &mut stream {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let request = format!(
                    "POST /x HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
                    MAX_BODY_BYTES + 1
                );
                let _ = stream.write_all(request.as_bytes());
                let mut reply = String::new();
                let _ = stream.read_to_string(&mut reply);
                assert!(reply.contains("413"), "expected 413: {reply}");
            }
            server.shutdown();
        }
    }

    #[test]
    fn cancellation_releases_workers_within_one_second() {
        let server = Server::start(0, health_handler()).expect("start");
        let mut slow = TcpStream::connect(server.addr()).expect("connect");
        let _ = slow.write_all(b"GET /health HTTP/1.1\r\n");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(server.active_workers(), 1);
        let started = std::time::Instant::now();
        server.shutdown();
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(server.active_workers(), 0);
    }
}
