//! A loopback server that answers a fixed number of requests and records
//! them.
//!
//! It binds `127.0.0.1` on an ephemeral port, so the destination a test's
//! provider reaches is a real loopback literal, and it records every request
//! it was given so a test can prove what was sent - and what was not.

use std::time::Duration;

/// The headers and body one request arrived with, as the fake server records
/// them. A test asserts on this instead of on a mock's call log.
#[derive(Clone, Debug)]
pub struct RecordedRequest {
    pub method: String,
    pub path: String,
    pub authorization: Option<String>,
    pub body: String,
}

/// A loopback server that answers every request with `respond`.
pub struct FakeServer {
    base_url: String,
    requests: std::sync::mpsc::Receiver<RecordedRequest>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl FakeServer {
    /// Start a server that answers every request with `respond`.
    pub fn start<F>(respond: F) -> Self
    where
        F: Fn(&RecordedRequest) -> String + Send + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        let port = listener.local_addr().expect("an address").port();
        let (sender, receiver) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let request = read_request(&mut stream);
                let _ = sender.send(request.clone());
                let body = respond(&request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = std::io::Write::write_all(&mut stream, response.as_bytes());
                let _ = std::io::Write::flush(&mut stream);
            }
        });
        Self {
            base_url: format!("http://127.0.0.1:{port}"),
            requests: receiver,
            handle: Some(handle),
        }
    }

    /// A server that answers one request with `body` and then goes quiet.
    pub fn answering(body: &'static str) -> Self {
        Self::start(move |_request| body.to_string())
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// The requests received so far.
    pub fn requests(&self) -> Vec<RecordedRequest> {
        self.requests.try_iter().collect()
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        // The listener closes with the process; the thread exits on its next
        // accept. Nothing here can fail the test.
        if let Some(handle) = self.handle.take() {
            drop(handle);
        }
    }
}

/// Read one HTTP request off a stream, headers and body.
fn read_request(stream: &mut std::net::TcpStream) -> RecordedRequest {
    use std::io::Read as _;

    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout sets");
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    let head_end = loop {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break buffer.len();
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = find_subsequence(&buffer, b"\r\n\r\n") {
            break position + 4;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..head_end.min(buffer.len())]).to_string();
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or_default().to_string();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let path = parts.next().unwrap_or_default().to_string();
    let mut authorization = None;
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name == "authorization" {
                authorization = Some(value.to_string());
            }
            if name == "content-length" {
                content_length = value.parse().unwrap_or(0);
            }
        }
    }
    let mut body = buffer[head_end.min(buffer.len())..].to_vec();
    while body.len() < content_length {
        let read = stream.read(&mut chunk).unwrap_or(0);
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    RecordedRequest {
        method,
        path,
        authorization,
        body: String::from_utf8_lossy(&body).to_string(),
    }
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
