//! HTTP transport abstraction and Innertube request building for the
//! YouTube client contract.
//!
//! The transport is a narrow trait so the client can be tested with mocks
//! and later backed by any HTTP library (reqwest/ureq — decision open, see
//! `DEPENDENCIES.md`). Request building follows the original's Innertube
//! usage (`WEB_REMIX` client, `music.youtube.com/youtubei/v1/...`,
//! bounded responses per `network/BoundedResponse.kt`).

use std::error::Error;
use std::fmt;

/// An outgoing HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    pub fn post(url: impl Into<String>, body: Vec<u8>) -> Self {
        Self {
            method: "POST".to_string(),
            url: url.into(),
            headers: Vec::new(),
            body,
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_string(), value.to_string()));
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// An incoming HTTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// Body as UTF-8 text, enforcing a hard size limit like the original's
    /// `bodyAsTextLimited` (`BoundedResponse.kt`).
    pub fn body_text_limited(&self, limit: usize) -> Result<String, TransportError> {
        if self.body.len() > limit {
            return Err(TransportError::ResponseTooLarge {
                size: self.body.len(),
                limit,
            });
        }
        String::from_utf8(self.body.clone()).map_err(|_| TransportError::InvalidUtf8)
    }
}

/// Transport-level failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The transport itself failed (network, TLS, ...).
    Io(String),
    /// Response body exceeded the caller's limit.
    ResponseTooLarge { size: usize, limit: usize },
    /// Response body was not valid UTF-8 where text was expected.
    InvalidUtf8,
    /// Non-success HTTP status.
    Status(u16),
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "transport error: {message}"),
            Self::ResponseTooLarge { size, limit } => {
                write!(f, "response body of {size} bytes exceeds limit of {limit}")
            }
            Self::InvalidUtf8 => write!(f, "response body is not valid UTF-8"),
            Self::Status(status) => write!(f, "unexpected HTTP status {status}"),
        }
    }
}

impl Error for TransportError {}

/// The narrow HTTP port the YouTube client is written against.
pub trait HttpTransport {
    fn execute(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;
}

/// Innertube client constants of the original (WEB_REMIX is the dominant
/// client, used 67× per the inventory).
pub const INNERTUBE_BASE_URL: &str = "https://music.youtube.com/youtubei/v1";
pub const CLIENT_NAME_WEB_REMIX: &str = "WEB_REMIX";
pub const CLIENT_VERSION_WEB_REMIX: &str = "1.20260615.03.00";

/// Default response limits of the original (`YouTubeRepository.kt`):
/// small responses 2 MiB, player/next 4 MiB, feeds 16 MiB.
pub const SMALL_RESPONSE_LIMIT: usize = 2 * 1024 * 1024;
pub const PLAYER_NEXT_RESPONSE_LIMIT: usize = 4 * 1024 * 1024;
pub const FEED_RESPONSE_LIMIT: usize = 16 * 1024 * 1024;

/// Innertube client built on a [`HttpTransport`].
pub struct InnerTubeClient<T: HttpTransport> {
    transport: T,
    api_key: String,
    client_name: String,
    client_version: String,
    content_language: String,
    content_country: String,
}

/// Appends `value` as a quoted JSON string with the required escapes
/// (`"`, `\` and control characters); other UTF-8 content passes through
/// unchanged. Used for user-provided values like search queries.
fn push_json_string(json: &mut String, value: &str) {
    json.push('"');
    for ch in value.chars() {
        match ch {
            '"' => json.push_str("\\\""),
            '\\' => json.push_str("\\\\"),
            '\n' => json.push_str("\\n"),
            '\r' => json.push_str("\\r"),
            '\t' => json.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                json.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => json.push(c),
        }
    }
    json.push('"');
}

impl<T: HttpTransport> InnerTubeClient<T> {
    pub fn new(
        transport: T,
        api_key: impl Into<String>,
        client_name: impl Into<String>,
        client_version: impl Into<String>,
        content_language: impl Into<String>,
        content_country: impl Into<String>,
    ) -> Self {
        Self {
            transport,
            api_key: api_key.into(),
            client_name: client_name.into(),
            client_version: client_version.into(),
            content_language: content_language.into(),
            content_country: content_country.into(),
        }
    }

    /// Builds the JSON `context` object the original sends with every
    /// Innertube request.
    /// `hl`/`gl` context fields, omitted entirely when the locale could not
    /// be derived (empty values) so the server applies its own default
    /// instead of the client silently pinning a language (project rule: no
    /// hardcoded locale fallbacks). Values are constrained to ASCII
    /// alphanumerics by the locale derivation, so no JSON escaping is
    /// needed here.
    fn locale_json(&self) -> String {
        let mut json = String::new();
        if !self.content_language.is_empty() {
            json.push_str(&format!(",\"hl\":\"{}\"", self.content_language));
        }
        if !self.content_country.is_empty() {
            json.push_str(&format!(",\"gl\":\"{}\"", self.content_country));
        }
        json
    }

    /// The inner fields of the Innertube `client` context object (without
    /// braces): `"clientName":"...","clientVersion":"..."[,"hl":"..."][,"gl":"..."]`.
    /// Built with explicit push_str so the brace structure at the call sites
    /// is unambiguous (the previous format!-based construction produced
    /// malformed JSON for `browse_request` — caught by the live anonymous
    /// fetch returning HTTP 400 while the substring-based mock tests stayed
    /// green).
    fn client_context_fields_json(&self) -> String {
        let mut json = String::from("\"clientName\":\"");
        json.push_str(&self.client_name);
        json.push_str("\",\"clientVersion\":\"");
        json.push_str(&self.client_version);
        json.push('"');
        json.push_str(&self.locale_json());
        json
    }

    pub fn context_json(&self) -> String {
        // {"context":{"client":{<fields>}}} — three opens, three closes.
        let mut json = String::from("{\"context\":{\"client\":");
        json.push('{');
        json.push_str(&self.client_context_fields_json());
        json.push_str("}}}");
        json
    }

    /// Builds a `browse` request for a browse id (feed/library/etc.).
    /// Body shape: `{"context":{"client":{<fields>}},"browseId":"..."[,"params":"..."]}`.
    pub fn browse_request(&self, browse_id: &str, params: Option<&str>) -> HttpRequest {
        let mut body = String::from("{\"context\":{\"client\":");
        body.push('{');
        body.push_str(&self.client_context_fields_json());
        body.push_str("}},\"browseId\":\"");
        body.push_str(browse_id);
        body.push('"');
        if let Some(params) = params {
            body.push_str(",\"params\":\"");
            body.push_str(params);
            body.push('"');
        }
        body.push('}');
        HttpRequest::post(
            format!("{INNERTUBE_BASE_URL}/browse?key={}", self.api_key),
            body.into_bytes(),
        )
        .with_header("Content-Type", "application/json")
    }

    /// Executes a request through the transport and enforces a success
    /// status, like the original's `expectSuccess = false` handling with
    /// explicit status checks.
    pub fn execute(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let response = self.transport.execute(request)?;
        if !(200..300).contains(&response.status) {
            return Err(TransportError::Status(response.status));
        }
        Ok(response)
    }

    /// Executes a `browse` request and returns the body text within the
    /// feed limit.
    pub fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<String, TransportError> {
        let request = self.browse_request(browse_id, params);
        let response = self.execute(&request)?;
        response.body_text_limited(FEED_RESPONSE_LIMIT)
    }

    /// Builds a `search` request for a query. The query is user input and is
    /// JSON-escaped via [`push_json_string`]; the body shape is
    /// `{"context":{"client":{<fields>}},"query":"..."}`.
    pub fn search_request(&self, query: &str) -> HttpRequest {
        let mut body = String::from("{\"context\":{\"client\":");
        body.push('{');
        body.push_str(&self.client_context_fields_json());
        body.push_str("}},\"query\":");
        push_json_string(&mut body, query);
        body.push('}');
        HttpRequest::post(
            format!("{INNERTUBE_BASE_URL}/search?key={}", self.api_key),
            body.into_bytes(),
        )
        .with_header("Content-Type", "application/json")
    }

    /// Executes a `search` request and returns the body text within the
    /// small-response limit (the original's 2 MiB category).
    pub fn search(&self, query: &str) -> Result<String, TransportError> {
        let request = self.search_request(query);
        let response = self.execute(&request)?;
        response.body_text_limited(SMALL_RESPONSE_LIMIT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Test double recording requests and returning canned responses.
    struct MockTransport {
        requests: Mutex<Vec<HttpRequest>>,
        response: Result<HttpResponse, TransportError>,
    }

    impl MockTransport {
        fn returning(response: HttpResponse) -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                response: Ok(response),
            }
        }

        fn failing(error: TransportError) -> Self {
            Self {
                requests: Mutex::new(Vec::new()),
                response: Err(error),
            }
        }
    }

    impl HttpTransport for MockTransport {
        fn execute(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
            self.requests.lock().unwrap().push(request.clone());
            self.response.clone()
        }
    }

    fn client(transport: MockTransport) -> InnerTubeClient<MockTransport> {
        InnerTubeClient::new(
            transport,
            "test-api-key",
            CLIENT_NAME_WEB_REMIX,
            CLIENT_VERSION_WEB_REMIX,
            "en",
            "US",
        )
    }

    #[test]
    fn browse_request_builds_innertube_url_and_body() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = client(transport);
        let request = client.browse_request("FEmusic_home", Some("param123"));
        assert_eq!(
            request.url,
            format!("{INNERTUBE_BASE_URL}/browse?key=test-api-key")
        );
        assert_eq!(request.method, "POST");
        assert_eq!(request.header("Content-Type"), Some("application/json"));
        let body = String::from_utf8(request.body).expect("utf8");
        assert!(body.contains("\"browseId\":\"FEmusic_home\""), "{body}");
        assert!(body.contains("\"params\":\"param123\""), "{body}");
        assert!(body.contains("\"clientName\":\"WEB_REMIX\""), "{body}");
        assert!(body.contains("\"hl\":\"en\""), "{body}");
        assert!(body.contains("\"gl\":\"US\""), "{body}");
    }

    #[test]
    fn browse_without_params_omits_params_field() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = client(transport);
        let request = client.browse_request("FEmusic_home", None);
        let body = String::from_utf8(request.body).expect("utf8");
        assert!(!body.contains("\"params\""), "{body}");
    }

    #[test]
    fn empty_locale_omits_hl_and_gl_fields() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = InnerTubeClient::new(
            transport,
            "test-api-key",
            CLIENT_NAME_WEB_REMIX,
            CLIENT_VERSION_WEB_REMIX,
            "",
            "",
        );
        let request = client.browse_request("FEmusic_home", None);
        let body = String::from_utf8(request.body).expect("utf8");
        assert!(!body.contains("\"hl\""), "{body}");
        assert!(!body.contains("\"gl\""), "{body}");
        assert!(body.contains("\"clientName\":\"WEB_REMIX\""), "{body}");
        // The context JSON stays valid JSON with the fields omitted.
        assert!(serde_json::from_str::<serde_json::Value>(&client.context_json()).is_ok());
    }

    #[test]
    fn partial_locale_includes_only_the_language() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = InnerTubeClient::new(
            transport,
            "test-api-key",
            CLIENT_NAME_WEB_REMIX,
            CLIENT_VERSION_WEB_REMIX,
            "de",
            "",
        );
        let body =
            String::from_utf8(client.browse_request("FEmusic_home", None).body).expect("utf8");
        assert!(body.contains("\"hl\":\"de\""), "{body}");
        assert!(!body.contains("\"gl\""), "{body}");
    }

    #[test]
    fn browse_request_body_is_valid_json_with_expected_structure() {
        // Structure assertions via real JSON parsing: substring checks alone
        // let a malformed body (misplaced braces) slip through, which the
        // live anonymous fetch exposed as HTTP 400.
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = client(transport);
        let request = client.browse_request("FEmusic_home", Some("param123"));
        let body = String::from_utf8(request.body).expect("utf8");
        let parsed: serde_json::Value =
            serde_json::from_str(&body).expect("browse body must be valid JSON");
        assert_eq!(parsed["browseId"], "FEmusic_home");
        assert_eq!(parsed["params"], "param123");
        assert_eq!(parsed["context"]["client"]["clientName"], "WEB_REMIX");
        assert_eq!(
            parsed["context"]["client"]["clientVersion"],
            CLIENT_VERSION_WEB_REMIX
        );
        assert_eq!(parsed["context"]["client"]["hl"], "en");
        assert_eq!(parsed["context"]["client"]["gl"], "US");
    }

    #[test]
    fn context_json_is_valid_json_with_expected_structure() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = client(transport);
        let parsed: serde_json::Value =
            serde_json::from_str(&client.context_json()).expect("context must be valid JSON");
        assert_eq!(parsed["context"]["client"]["clientName"], "WEB_REMIX");
        assert_eq!(
            parsed["context"]["client"]["clientVersion"],
            CLIENT_VERSION_WEB_REMIX
        );
        assert_eq!(parsed["context"]["client"]["hl"], "en");
        assert_eq!(parsed["context"]["client"]["gl"], "US");
    }

    #[test]
    fn search_request_body_is_valid_json_with_escaped_query() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{}".to_vec(),
        });
        let client = client(transport);
        // User input with characters that must be JSON-escaped.
        let query = "a\"b\\c\nd\te";
        let request = client.search_request(query);
        assert_eq!(
            request.url,
            format!("{INNERTUBE_BASE_URL}/search?key=test-api-key")
        );
        assert_eq!(request.method, "POST");
        assert_eq!(request.header("Content-Type"), Some("application/json"));
        let body = String::from_utf8(request.body).expect("utf8");
        let parsed: serde_json::Value =
            serde_json::from_str(&body).expect("search body must be valid JSON");
        // The query round-trips through the escaping unchanged.
        assert_eq!(parsed["query"], query);
        assert_eq!(parsed["context"]["client"]["clientName"], "WEB_REMIX");
    }

    #[test]
    fn search_executes_through_transport_and_returns_body() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{\"contents\":{}}".to_vec(),
        });
        let client = client(transport);
        assert_eq!(
            client.search("daft punk"),
            Ok("{\"contents\":{}}".to_string())
        );
        let recorded = client.transport.requests.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].url.contains("/search?key=test-api-key"));
    }

    #[test]
    fn search_applies_the_small_response_limit() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: vec![b'x'; SMALL_RESPONSE_LIMIT + 1],
        });
        let client = client(transport);
        assert_eq!(
            client.search("q"),
            Err(TransportError::ResponseTooLarge {
                size: SMALL_RESPONSE_LIMIT + 1,
                limit: SMALL_RESPONSE_LIMIT
            })
        );
    }

    #[test]
    fn browse_executes_through_transport_and_returns_body() {
        let transport = MockTransport::returning(HttpResponse {
            status: 200,
            headers: vec![],
            body: b"{\"contents\":{}}".to_vec(),
        });
        let client = client(transport);
        let body = client.browse("FEmusic_home", None).expect("browse");
        assert_eq!(body, "{\"contents\":{}}");
        let recorded = client.transport.requests.lock().unwrap();
        assert_eq!(recorded.len(), 1);
        assert!(recorded[0].url.contains("/browse?key=test-api-key"));
    }

    #[test]
    fn non_success_status_is_an_error() {
        let transport = MockTransport::returning(HttpResponse {
            status: 429,
            headers: vec![],
            body: vec![],
        });
        let client = client(transport);
        assert_eq!(
            client.browse("FEmusic_home", None),
            Err(TransportError::Status(429))
        );
    }

    #[test]
    fn transport_failure_propagates() {
        let transport = MockTransport::failing(TransportError::Io("offline".to_string()));
        let client = client(transport);
        assert_eq!(
            client.browse("FEmusic_home", None),
            Err(TransportError::Io("offline".to_string()))
        );
    }

    #[test]
    fn body_limit_is_enforced() {
        let response = HttpResponse {
            status: 200,
            headers: vec![],
            body: vec![b'x'; 100],
        };
        assert!(response.body_text_limited(100).is_ok());
        assert_eq!(
            response.body_text_limited(99),
            Err(TransportError::ResponseTooLarge {
                size: 100,
                limit: 99
            })
        );
    }

    #[test]
    fn invalid_utf8_body_is_rejected() {
        let response = HttpResponse {
            status: 200,
            headers: vec![],
            body: vec![0xff, 0xfe],
        };
        assert_eq!(
            response.body_text_limited(100),
            Err(TransportError::InvalidUtf8)
        );
    }

    #[test]
    fn header_lookup_is_case_insensitive() {
        let request = HttpRequest::post("https://example.invalid", vec![])
            .with_header("Content-Type", "application/json");
        assert_eq!(request.header("content-type"), Some("application/json"));
        assert_eq!(request.header("X-Missing"), None);
    }
}
