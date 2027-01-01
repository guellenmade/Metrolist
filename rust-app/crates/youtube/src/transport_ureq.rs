//! Blocking HTTP transport for the YouTube/InnerTube client, backed by ureq.
//!
//! Ported from the Kotlin original's networking layer:
//! `shared/src/commonMain/kotlin/com/metrolist/shared/network/BoundedResponse.kt`
//! (`bodyAsBytesLimited`: fail fast when the declared `Content-Length` exceeds
//! the limit, otherwise read at most one byte past the limit) and the Ktor
//! `HttpClient` calls of `YouTubeRepository.kt`. The hard body cap implemented
//! here is [`FEED_RESPONSE_LIMIT`](crate::client::FEED_RESPONSE_LIMIT); smaller
//! per-endpoint limits are enforced by the caller via
//! [`HttpResponse::body_text_limited`](crate::client::HttpResponse::body_text_limited),
//! exactly like the original's `bodyAsTextLimited`.
//!
//! Documented deviations from the original:
//! * The original signals an oversized body by returning `null`; the port
//!   returns [`TransportError::ResponseTooLarge`](crate::client::TransportError::ResponseTooLarge)
//!   carrying the declared (`Content-Length`) or observed byte count, as the
//!   contract in [`crate::client`] requires.
//! * HTTP status codes are never transport errors: like the original's
//!   `expectSuccess = false` handling, every status (including 4xx/5xx) is
//!   delivered as an [`HttpResponse`](crate::client::HttpResponse) and checked
//!   by the caller ([`InnerTubeClient::execute`](crate::client::InnerTubeClient::execute)).
//!   In ureq terms this is `http_status_as_error(false)` (ureq's default is
//!   `true`, which would turn 4xx/5xx into errors).
//! * The original runs on Ktor's suspending IO; this port is blocking because
//!   [`HttpTransport::execute`](crate::client::HttpTransport::execute) is sync.
//!   One ureq `Agent` (with connection pooling) is held per [`UreqTransport`].
//! * ureq appends its default `User-Agent`, `Accept` and `Accept-Encoding`
//!   headers only when the request does not set them itself. With ureq's
//!   default `gzip` feature a gzipped response is decoded transparently, in
//!   which case the forwarded `Content-Length`/`Content-Encoding` headers
//!   describe the wire form, not the returned body.

use std::fmt;
use std::io::Read;
use std::time::Duration;

use crate::client::{
    HttpRequest, HttpResponse, HttpTransport, TransportError, FEED_RESPONSE_LIMIT,
};

/// Default timeout for connection setup (DNS, TCP connect, TLS handshake).
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Default timeout for a whole call, including reading the response body.
pub const DEFAULT_OVERALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Blocking [`HttpTransport`] implementation backed by ureq.
///
/// Every HTTP status is returned as [`Ok`]`(HttpResponse)`; only real
/// transport failures (DNS, connect, TLS, timeout, IO) and bodies above
/// [`FEED_RESPONSE_LIMIT`] surface as [`TransportError`]. Response bodies are
/// read with the same bounded strategy as the original's `bodyAsBytesLimited`.
///
/// Cloning is cheap: the underlying ureq `Agent` is reference counted, so
/// clones share the connection pool.
#[derive(Clone)]
pub struct UreqTransport {
    agent: ureq::Agent,
    connect_timeout: Duration,
    overall_timeout: Duration,
}

impl UreqTransport {
    /// Creates a transport with [`DEFAULT_CONNECT_TIMEOUT`] and
    /// [`DEFAULT_OVERALL_TIMEOUT`].
    pub fn new() -> Self {
        Self::with_timeouts(DEFAULT_CONNECT_TIMEOUT, DEFAULT_OVERALL_TIMEOUT)
    }

    /// Creates a transport with the given connection-setup and overall
    /// timeouts. The overall timeout covers the whole call including reading
    /// the response body (ureq's `timeout_global`).
    pub fn with_timeouts(connect_timeout: Duration, overall_timeout: Duration) -> Self {
        let config = ureq::Agent::config_builder()
            // Status codes are delivered as responses, never as errors: the
            // InnerTube client checks them itself (expectSuccess = false).
            .http_status_as_error(false)
            .timeout_connect(Some(connect_timeout))
            .timeout_global(Some(overall_timeout))
            .build();
        Self {
            agent: ureq::Agent::new_with_config(config),
            connect_timeout,
            overall_timeout,
        }
    }

    /// The configured connection-setup timeout.
    pub fn connect_timeout(&self) -> Duration {
        self.connect_timeout
    }

    /// The configured overall timeout, including the response body read.
    pub fn overall_timeout(&self) -> Duration {
        self.overall_timeout
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for UreqTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UreqTransport")
            .field("connect_timeout", &self.connect_timeout)
            .field("overall_timeout", &self.overall_timeout)
            .finish_non_exhaustive()
    }
}

impl HttpTransport for UreqTransport {
    fn execute(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let method = ureq::http::Method::from_bytes(request.method.as_bytes()).map_err(|e| {
            TransportError::Io(format!("invalid HTTP method {:?}: {e}", request.method))
        })?;
        let mut builder = ureq::http::Request::builder()
            .method(method)
            .uri(request.url.as_str());
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        // Invalid URIs or header names/values surface here as http::Error.
        let http_request = builder
            .body(request.body.as_slice())
            .map_err(|e| TransportError::Io(format!("invalid HTTP request: {e}")))?;
        let response = self
            .agent
            .run(http_request)
            .map_err(|e| TransportError::Io(e.to_string()))?;
        let status = response.status().as_u16();
        let headers = response
            .headers()
            .iter()
            .map(|(name, value)| {
                (
                    name.as_str().to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            })
            .collect();
        let body = read_body_limited(response.into_body(), FEED_RESPONSE_LIMIT)?;
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

/// Reads a response body like the original's `bodyAsBytesLimited`
/// (`BoundedResponse.kt`): fail fast when the declared `Content-Length`
/// exceeds `limit`, otherwise read at most one byte past the limit and fail
/// if the body turned out to be longer. `size` in the error is the declared
/// length in the first case and the observed byte count (`limit + 1`) in the
/// second, matching what the original could know at the point of failure.
fn read_body_limited(body: ureq::Body, limit: usize) -> Result<Vec<u8>, TransportError> {
    if let Some(declared) = body.content_length() {
        if declared > limit as u64 {
            return Err(TransportError::ResponseTooLarge {
                size: declared.min(usize::MAX as u64) as usize,
                limit,
            });
        }
    }
    // `take` caps the read at limit + 1 bytes, so a malicious server cannot
    // exhaust memory; any unread remainder is abandoned when the reader is
    // dropped (the connection is not reused).
    let mut limited = body.into_reader().take(limit as u64 + 1);
    let mut buf = Vec::new();
    limited
        .read_to_end(&mut buf)
        .map_err(|e| TransportError::Io(e.to_string()))?;
    if buf.len() > limit {
        return Err(TransportError::ResponseTooLarge {
            size: buf.len(),
            limit,
        });
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::{Shutdown, TcpListener, TcpStream};
    use std::sync::mpsc::{self, Receiver};
    use std::thread::{self, JoinHandle};

    /// A request as parsed by the loopback test server.
    #[derive(Debug, Clone)]
    struct RecordedRequest {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    }

    /// Case-insensitive header lookup over name/value pairs.
    fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Reads one HTTP request (request line, headers, `Content-Length` body)
    /// from the stream. The head is read byte by byte so no body bytes are
    /// over-read into a buffer that would be lost afterwards.
    fn read_request(stream: &mut TcpStream) -> RecordedRequest {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            stream.read_exact(&mut byte).expect("read request head");
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
            assert!(head.len() < 64 * 1024, "request head too large");
        }
        let head = String::from_utf8(head).expect("request head is utf8");
        let mut lines = head.split("\r\n");
        let request_line = lines.next().expect("request line");
        let mut parts = request_line.split(' ');
        let method = parts.next().expect("method").to_string();
        let path = parts.next().expect("path").to_string();
        let headers: Vec<(String, String)> = lines
            .filter(|line| !line.is_empty())
            .map(|line| {
                let (name, value) = line.split_once(':').expect("header colon");
                (name.trim().to_string(), value.trim().to_string())
            })
            .collect();
        let content_length = header_value(&headers, "content-length")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let mut body = vec![0u8; content_length];
        stream.read_exact(&mut body).expect("read request body");
        RecordedRequest {
            method,
            path,
            headers,
            body,
        }
    }

    /// Writes a complete `Content-Length` delimited response.
    fn write_response(stream: &mut TcpStream, status: &str, headers: &[(&str, &str)], body: &[u8]) {
        let mut head = format!("HTTP/1.1 {status}\r\n");
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        ));
        stream.write_all(head.as_bytes()).expect("write head");
        stream.write_all(body).expect("write body");
    }

    /// Spawns a single-connection HTTP server on 127.0.0.1:0. Returns the base
    /// URL, a channel receiving the parsed request, and the server thread.
    /// The handler writes the raw response to the stream.
    fn spawn_server(
        handler: impl FnOnce(&RecordedRequest, &mut TcpStream) + Send + 'static,
    ) -> (String, Receiver<RecordedRequest>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().expect("local addr").port();
        let (tx, rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            // Timeouts so a broken client fails the test instead of hanging it.
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .expect("read timeout");
            stream
                .set_write_timeout(Some(Duration::from_secs(10)))
                .expect("write timeout");
            let request = read_request(&mut stream);
            tx.send(request.clone()).expect("send recorded request");
            handler(&request, &mut stream);
        });
        (format!("http://127.0.0.1:{port}"), rx, handle)
    }

    #[test]
    fn post_roundtrip_delivers_status_headers_and_body() {
        let (base, rx, handle) = spawn_server(|_request, stream| {
            write_response(
                stream,
                "200 OK",
                &[
                    ("Content-Type", "application/json"),
                    ("X-Test-Header", "hello"),
                ],
                br#"{"ok":true}"#,
            );
        });
        let transport = UreqTransport::new();
        let request = HttpRequest::post(
            format!("{base}/youtubei/v1/browse?key=abc"),
            br#"{"context":{}}"#.to_vec(),
        )
        .with_header("Content-Type", "application/json")
        .with_header("X-Custom", "custom-value");

        let response = transport.execute(&request).expect("execute");
        assert_eq!(response.status, 200);
        assert_eq!(
            header_value(&response.headers, "x-test-header"),
            Some("hello")
        );
        assert_eq!(
            header_value(&response.headers, "content-type"),
            Some("application/json")
        );
        assert_eq!(response.body, br#"{"ok":true}"#.to_vec());

        let recorded = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("recorded request");
        assert_eq!(recorded.method, "POST");
        assert_eq!(recorded.path, "/youtubei/v1/browse?key=abc");
        assert_eq!(
            header_value(&recorded.headers, "content-type"),
            Some("application/json")
        );
        assert_eq!(
            header_value(&recorded.headers, "x-custom"),
            Some("custom-value")
        );
        assert_eq!(recorded.body, br#"{"context":{}}"#.to_vec());
        handle.join().expect("server thread");
    }

    #[test]
    fn get_request_uses_the_request_method() {
        let (base, rx, handle) = spawn_server(|_request, stream| {
            write_response(stream, "200 OK", &[("Content-Type", "text/plain")], b"hi");
        });
        let transport = UreqTransport::new();
        let request = HttpRequest {
            method: "GET".to_string(),
            url: format!("{base}/youtubei/v1/player"),
            headers: vec![],
            body: vec![],
        };

        let response = transport.execute(&request).expect("execute");
        assert_eq!(response.status, 200);
        assert_eq!(response.body, b"hi".to_vec());

        let recorded = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("recorded request");
        assert_eq!(recorded.method, "GET");
        assert_eq!(recorded.path, "/youtubei/v1/player");
        assert!(recorded.body.is_empty());
        handle.join().expect("server thread");
    }

    #[test]
    fn error_status_is_delivered_as_ok_response() {
        let (base, _rx, handle) = spawn_server(|_request, stream| {
            write_response(
                stream,
                "404 Not Found",
                &[("Content-Type", "text/plain")],
                b"no",
            );
        });
        let transport = UreqTransport::new();
        let request = HttpRequest::post(format!("{base}/browse"), vec![]);

        // 4xx/5xx must NOT surface as Err; the caller checks the status.
        let response = transport
            .execute(&request)
            .expect("404 is not a transport error");
        assert_eq!(response.status, 404);
        assert_eq!(response.body, b"no".to_vec());
        handle.join().expect("server thread");
    }

    #[test]
    fn connection_refused_is_a_transport_error() {
        // Grab a port and release it again so connections are refused.
        let port = TcpListener::bind("127.0.0.1:0")
            .expect("bind loopback")
            .local_addr()
            .expect("local addr")
            .port();
        let transport = UreqTransport::new();
        let request = HttpRequest::post(format!("http://127.0.0.1:{port}/browse"), vec![]);

        match transport.execute(&request) {
            Err(TransportError::Io(message)) => assert!(!message.is_empty()),
            other => panic!("expected TransportError::Io, got {other:?}"),
        }
    }

    #[test]
    fn body_over_the_limit_is_rejected_while_reading() {
        let (base, _rx, handle) = spawn_server(|_request, stream| {
            // Close-delimited response (no Content-Length) larger than the cap.
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n";
            stream.write_all(head.as_bytes()).expect("write head");
            let chunk = vec![b'x'; 64 * 1024];
            let mut sent = 0usize;
            while sent <= FEED_RESPONSE_LIMIT {
                // The client stops reading at limit + 1 bytes and hangs up;
                // a failed write means it did, so stop quietly.
                if stream.write_all(&chunk).is_err() {
                    break;
                }
                sent += chunk.len();
            }
        });
        let transport = UreqTransport::new();
        let request = HttpRequest::post(format!("{base}/feed"), vec![]);

        match transport.execute(&request) {
            Err(TransportError::ResponseTooLarge { size, limit }) => {
                assert_eq!(limit, FEED_RESPONSE_LIMIT);
                // The bounded read stops exactly one byte past the limit.
                assert_eq!(size, FEED_RESPONSE_LIMIT + 1);
            }
            other => panic!("expected ResponseTooLarge, got {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn declared_content_length_over_the_limit_is_rejected_before_reading() {
        let (base, _rx, handle) = spawn_server(|_request, stream| {
            let declared = FEED_RESPONSE_LIMIT + 5000;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {declared}\r\nConnection: close\r\n\r\n"
            );
            stream.write_all(head.as_bytes()).expect("write head");
            // The client must fail fast on the declared length; close the
            // write side instead of sending the announced body.
            let _ = stream.shutdown(Shutdown::Write);
        });
        let transport = UreqTransport::new();
        let request = HttpRequest::post(format!("{base}/feed"), vec![]);

        match transport.execute(&request) {
            Err(TransportError::ResponseTooLarge { size, limit }) => {
                assert_eq!(limit, FEED_RESPONSE_LIMIT);
                assert_eq!(size, FEED_RESPONSE_LIMIT + 5000);
            }
            other => panic!("expected ResponseTooLarge, got {other:?}"),
        }
        handle.join().expect("server thread");
    }

    #[test]
    fn overall_timeout_is_a_transport_error() {
        let (base, _rx, handle) = spawn_server(|_request, stream| {
            // Accept the request but answer far too late. The client has hung
            // up by then, so writes are best-effort.
            thread::sleep(Duration::from_secs(2));
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nlate");
        });
        let transport =
            UreqTransport::with_timeouts(Duration::from_secs(5), Duration::from_millis(200));
        let request = HttpRequest::post(format!("{base}/browse"), vec![]);

        match transport.execute(&request) {
            Err(TransportError::Io(message)) => {
                assert!(message.contains("timeout"), "{message}")
            }
            other => panic!("expected TransportError::Io (timeout), got {other:?}"),
        }
        handle.join().expect("server thread");
    }
}
