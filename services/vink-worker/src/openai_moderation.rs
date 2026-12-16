//! OpenAI moderation evaluator for submitted Works (`VINK_EVALUATOR=openai-moderation`).
//!
//! Only `POST https://api.openai.com/v1/moderations` with [`MODEL`] is ever called. OpenAI
//! documents that endpoint as free; the URL and the model are constants, with no setting that
//! could point the key at a billed endpoint.
//!
//! The answer maps to two outcomes: nothing flagged approves, anything flagged goes to people.
//! The categories cover safety, not spam, copyright or literary quality, and fiction may be
//! flagged wrongly, so the evaluator never rejects (#639 M05 needs grounds it cannot give). An
//! error, a timeout or a malformed answer never approves (MOD-08).
//!
//! The text is data: the endpoint classifies and follows no instruction in it. Neither the text,
//! the key nor the provider's body is logged.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::net::SocketAddr;
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Bytes;
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue, USER_AGENT};
use hyper::{Method, Uri};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::connect::proxy::Tunnel;
use serde::{Deserialize, Serialize};
use tower_service::Service as _;
use uuid::Uuid;

use crate::config::Profile;
use crate::domain::moderation::{RawEvaluatorOutput, WorkEvaluatorAnswer};
use crate::evaluation_settings::{EvaluationSettings, Evaluator};
use crate::persistence::evaluation::SubmittedText;

/// The only model sent, also recorded as the decision's `evaluator_model`.
pub const MODEL: &str = "omni-moderation-latest";
const ENDPOINT: &str = "https://api.openai.com/v1/moderations";
pub const KEY_FILE_VARIABLE: &str = "VINK_OPENAI_API_KEY_FILE";
/// Required CONNECT proxy in the production profile.
pub const PROXY_VARIABLE: &str = "VINK_OPENAI_PROXY";
/// Below the 30 s claim lease, so a second worker never repeats a call still in flight.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Characters per input. Each part gets its own result, so a long work is judged throughout.
const PART_CHARS: usize = 8_000;
const MAX_BODY: usize = 1024 * 1024;
const APPROVED: &str = "Tác phẩm đã qua bước kiểm tra an toàn nội dung tự động bằng AI. \
                        Kết quả này không đánh giá chất lượng văn chương.";

pub struct OpenAiModeration {
    transport: Transport,
    endpoint: Uri,
    key_file: PathBuf,
    timeout: Duration,
}

/// Straight to the endpoint or through a CONNECT tunnel. TLS ends at the endpoint either way,
/// redirects are not followed and no proxy is picked up from the environment.
enum Transport {
    Direct(HttpsConnector<HttpConnector>),
    Tunnelled(HttpsConnector<Tunnel<HttpConnector>>),
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'static str,
    input: &'a [String],
}

/// The fields Vink reads; the provider may add others.
#[derive(Deserialize)]
struct Response {
    id: String,
    model: String,
    results: Vec<PartResult>,
}

#[derive(Deserialize)]
struct PartResult {
    flagged: bool,
    #[serde(deserialize_with = "categories")]
    categories: BTreeMap<String, bool>,
}

// Fail closed on missing, null or duplicate category flags. A later false
// must never overwrite an earlier true in an untrusted JSON object.
fn categories<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, bool>, D::Error> {
    struct Flags;
    impl<'de> serde::de::Visitor<'de> for Flags {
        type Value = BTreeMap<String, bool>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique moderation flags")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut flags = BTreeMap::new();
            while let Some((name, flag)) = map.next_entry()? {
                if flags.insert(name, flag).is_some() {
                    return Err(serde::de::Error::custom("duplicate flag"));
                }
            }
            Ok(flags)
        }
    }
    d.deserialize_map(Flags)
}

const REQUIRED: &[&str] = &[
    "sexual",
    "sexual/minors",
    "harassment",
    "harassment/threatening",
    "hate",
    "hate/threatening",
    "illicit",
    "illicit/violent",
    "self-harm",
    "self-harm/intent",
    "self-harm/instructions",
    "violence",
    "violence/graphic",
];

impl OpenAiModeration {
    /// `None` unless the settings select this evaluator and the consumer runs.
    pub fn from_lookup(
        profile: Profile,
        settings: &EvaluationSettings,
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, String> {
        if !settings.enabled || settings.evaluator != Evaluator::OpenAiModeration {
            return Ok(None);
        }
        if get("VINK_OPENAI_API_KEY").is_some() {
            return Err(format!(
                "VINK_OPENAI_API_KEY: not accepted; use {KEY_FILE_VARIABLE}"
            ));
        }
        let key_file = get(KEY_FILE_VARIABLE)
            .filter(|path| !path.trim().is_empty())
            .ok_or_else(|| format!("{KEY_FILE_VARIABLE}: missing (private secret file)"))?;
        let key_file = PathBuf::from(key_file);
        authorization(&key_file).map_err(|error| format!("{KEY_FILE_VARIABLE}: {error}"))?;
        let proxy = get(PROXY_VARIABLE)
            .filter(|raw| !raw.trim().is_empty())
            .map(|raw| connect_proxy(&raw))
            .transpose()
            .map_err(|error| format!("{PROXY_VARIABLE}: {error}"))?;
        if profile == Profile::Production && proxy.is_none() {
            return Err(format!(
                "{PROXY_VARIABLE}: production requires a CONNECT proxy"
            ));
        }
        Self::build(key_file, Uri::from_static(ENDPOINT), proxy, TIMEOUT)
            .map(Some)
            .map_err(str::to_owned)
    }

    /// Test seam: plain HTTP to a fake provider on this machine, never to another host.
    #[doc(hidden)]
    pub fn loopback(
        key_file: PathBuf,
        address: SocketAddr,
        timeout: Duration,
    ) -> Result<Self, &'static str> {
        if !address.ip().is_loopback() {
            return Err("the fake provider must listen on loopback");
        }
        let endpoint = format!("http://{address}/v1/moderations")
            .parse()
            .map_err(|_| "invalid loopback address")?;
        authorization(&key_file)?;
        Self::build(key_file, endpoint, None, timeout)
    }

    fn build(
        key_file: PathBuf,
        endpoint: Uri,
        proxy: Option<Uri>,
        timeout: Duration,
    ) -> Result<Self, &'static str> {
        let tls = HttpsConnectorBuilder::new()
            .with_provider_and_webpki_roots(rustls::crypto::ring::default_provider())
            .map_err(|_| "cannot initialize the HTTPS client")?;
        // Plain HTTP only for the loopback test seam.
        let tls = if endpoint.scheme_str() == Some("http") {
            tls.https_or_http()
        } else {
            tls.https_only()
        }
        .enable_http1();
        let mut tcp = HttpConnector::new();
        tcp.enforce_http(false);

        let transport = match proxy {
            None => Transport::Direct(tls.wrap_connector(tcp)),
            Some(proxy) => Transport::Tunnelled(tls.wrap_connector(Tunnel::new(proxy, tcp))),
        };
        Ok(Self {
            transport,
            endpoint,
            key_file,
            timeout,
        })
    }

    /// Ask about one submission. Every failure is an answer that does not approve.
    pub(crate) async fn moderate(
        &self,
        job: Uuid,
        text: impl Future<Output = Option<SubmittedText>>,
    ) -> WorkEvaluatorAnswer {
        match tokio::time::timeout(self.timeout, self.call(text)).await {
            Ok(Ok((body, count))) => verdict(job, &body, count),
            Err(_) => {
                tracing::warn!(%job, "openai moderation timed out");
                WorkEvaluatorAnswer::Timeout
            }
            Ok(Err(Failure(reason, status))) => {
                tracing::warn!(%job, reason, status, "openai moderation failed");
                WorkEvaluatorAnswer::ProviderError
            }
        }
    }

    async fn call(
        &self,
        text: impl Future<Output = Option<SubmittedText>>,
    ) -> Result<(Bytes, usize), Failure> {
        // Resolve DNS, CONNECT and verify TLS before polling the authority query.
        // A withdrawal during connection setup must prevent even the first body byte.
        let stream = match &self.transport {
            Transport::Direct(tcp) => tcp.clone().call(self.endpoint.clone()).await,
            Transport::Tunnelled(proxy) => proxy.clone().call(self.endpoint.clone()).await,
        }
        .map_err(|_| Failure("connection", None))?;
        let (mut sender, connection) = hyper::client::conn::http1::handshake(stream)
            .await
            .map_err(|_| Failure("handshake", None))?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        // Revalidate the mounted file on every call.
        let key = authorization(&self.key_file).map_err(|reason| Failure(reason, None))?;
        let text = text.await.ok_or(Failure("claim unavailable", None))?;
        let parts = parts(&text.title, &text.source);
        let payload = serde_json::to_vec(&Request {
            model: MODEL,
            input: &parts,
        })
        .expect("strings serialize");
        let request = hyper::Request::builder()
            .method(Method::POST)
            .uri(self.endpoint.path())
            .header(
                hyper::header::HOST,
                self.endpoint.authority().expect("fixed authority").as_str(),
            )
            .header(AUTHORIZATION, key)
            .header(CONTENT_TYPE, "application/json")
            .header(
                USER_AGENT,
                concat!("vink-worker/", env!("CARGO_PKG_VERSION")),
            )
            .body(Full::<Bytes>::from(payload))
            .expect("fixed request parts");
        let response = sender
            .send_request(request)
            .await
            .map_err(|_| Failure("network", None))?;
        let status = response.status();
        if status != hyper::StatusCode::OK {
            return Err(Failure("status", Some(status.as_u16())));
        }
        Limited::new(response.into_body(), MAX_BODY)
            .collect()
            .await
            .map(|body| (body.to_bytes(), parts.len()))
            .map_err(|_| Failure("body unreadable or too large", None))
    }
}

/// A fixed reason and the HTTP status, if one arrived. Never the provider's text.
struct Failure(&'static str, Option<u16>);

/// Approve only when every part has a result and none is flagged.
fn verdict(job: Uuid, body: &[u8], expected: usize) -> WorkEvaluatorAnswer {
    let Ok(response) = serde_json::from_slice::<Response>(body) else {
        return WorkEvaluatorAnswer::InvalidOutput;
    };
    if response.id.trim().is_empty() || !response.model.starts_with("omni-moderation-") {
        return WorkEvaluatorAnswer::InvalidOutput;
    }
    let results = response.results;
    if results.len() != expected
        || results.iter().any(|part| {
            REQUIRED
                .iter()
                .any(|key| !part.categories.contains_key(*key))
        })
    {
        return WorkEvaluatorAnswer::InvalidOutput;
    }
    let flagged = results
        .iter()
        .filter(|part| part.flagged || part.categories.values().any(|hit| *hit))
        .count();
    if flagged > 0 {
        tracing::info!(%job, flagged_parts = flagged, parts = expected, "openai moderation flagged a submission");
        return WorkEvaluatorAnswer::Uncertain;
    }
    WorkEvaluatorAnswer::from_output(RawEvaluatorOutput {
        verdict: "approve".into(),
        reason_code: None,
        message: Some(APPROVED.into()),
    })
}

/// Title and source cut into parts of at most [`PART_CHARS`], after a line break when one exists.
/// Nothing is dropped: the parts joined give back the input.
fn parts(title: &str, source: &str) -> Vec<String> {
    let text = format!("{title}\n\n{source}");
    let mut rest = text.as_str();
    let mut parts = Vec::new();
    while let Some((limit, _)) = rest.char_indices().nth(PART_CHARS) {
        let cut = rest[..limit].rfind('\n').map_or(limit, |line| line + 1);
        let (part, tail) = rest.split_at(cut);
        parts.push(part.to_owned());
        rest = tail;
    }
    parts.push(rest.to_owned());
    parts
}

/// `http://host:port` and nothing else: the proxy only opens a tunnel.
fn connect_proxy(raw: &str) -> Result<Uri, &'static str> {
    const SHAPE: &str = "expected http://host:port without credentials, path or query";
    let uri: Uri = raw.trim().parse().map_err(|_| SHAPE)?;
    let plain = uri.scheme_str() == Some("http")
        && uri.port_u16().is_some_and(|port| port != 0)
        && uri
            .authority()
            .is_some_and(|host| !host.as_str().contains('@'))
        && uri.path() == "/"
        && uri.query().is_none();
    plain.then_some(uri).ok_or(SHAPE)
}

/// The bearer header from a private key file. The same descriptor is checked and read.
fn authorization(path: &Path) -> Result<HeaderValue, &'static str> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| "API key file is not readable")?;
    let meta = file
        .metadata()
        .map_err(|_| "API key file metadata unavailable")?;
    if !meta.is_file() || meta.permissions().mode() & 0o7777 != 0o600 {
        return Err("API key must be a file without group or other access (chmod 600)");
    }
    let mut token = String::new();
    file.take(1025)
        .read_to_string(&mut token)
        .map_err(|_| "cannot read API key file")?;
    let key = token.trim_end_matches(['\r', '\n']);
    let valid = token.len() <= 1024
        && key.strip_prefix("sk-").is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        });
    if !valid {
        return Err("API key file must contain one OpenAI key");
    }
    let mut header =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| "invalid API key header")?;
    header.set_sensitive(true);
    Ok(header)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::http::{HeaderMap, StatusCode, Uri};
    use serde_json::{Value, json};

    use super::*;
    use crate::domain::moderation::EvaluatorOutcome;

    struct KeyFile(PathBuf);

    impl KeyFile {
        fn new(content: &str, mode: u32) -> Self {
            let path = std::env::temp_dir().join(format!("vink-openai-{}", Uuid::now_v7()));
            std::fs::write(&path, content).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            Self(path)
        }
    }

    impl Drop for KeyFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn settings(evaluator: &'static str) -> EvaluationSettings {
        EvaluationSettings::from_lookup(Profile::Production, |key| {
            (key == "VINK_EVALUATOR").then(|| evaluator.to_owned())
        })
        .unwrap()
    }

    type Seen = Arc<Mutex<Vec<(String, HeaderMap, Value)>>>;

    async fn provider(status: StatusCode, body: String, delay: Duration) -> (SocketAddr, Seen) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let seen = Seen::default();
        let log = seen.clone();
        let app =
            axum::Router::new().fallback(move |uri: Uri, headers: HeaderMap, sent: String| {
                let (log, body) = (log.clone(), body.clone());
                async move {
                    let sent = serde_json::from_str(&sent).unwrap();
                    log.lock().unwrap().push((uri.to_string(), headers, sent));
                    tokio::time::sleep(delay).await;
                    (status, [("location", "/elsewhere")], body)
                }
            });
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (address, seen)
    }

    fn result(flagged: bool, sexual: bool) -> Value {
        json!({"flagged": flagged, "categories": {
                   "sexual": sexual, "sexual/minors": false,
                   "harassment": false, "harassment/threatening": false,
                   "hate": false, "hate/threatening": false,
                   "illicit": false, "illicit/violent": false,
                   "self-harm": false, "self-harm/intent": false, "self-harm/instructions": false,
                   "violence": false, "violence/graphic": false
               },
               "category_scores": {"sexual": 0.1}})
    }

    async fn ask(status: StatusCode, body: String) -> (EvaluatorOutcome, Seen) {
        let key = KeyFile::new("sk-fixture_key\n", 0o600);
        let (address, seen) = provider(status, body, Duration::ZERO).await;
        let client =
            OpenAiModeration::loopback(key.0.clone(), address, Duration::from_secs(5)).unwrap();
        let text = SubmittedText {
            title: "Mưa".into(),
            source: "Dòng thơ.\n\nDòng sau.".into(),
        };
        let answer = client.moderate(Uuid::now_v7(), async { Some(text) }).await;
        (answer.outcome(), seen)
    }

    #[test]
    fn only_the_free_moderation_endpoint_is_reachable() {
        let key = KeyFile::new("sk-fixture_key", 0o600);
        let path = key.0.to_str().unwrap().to_owned();
        let client =
            OpenAiModeration::from_lookup(Profile::Local, &settings("openai-moderation"), |name| {
                // Names an operator might try: none of them moves the endpoint.
                match name {
                    KEY_FILE_VARIABLE => Some(path.clone()),
                    "VINK_OPENAI_BASE_URL" | "OPENAI_BASE_URL" => {
                        Some("https://example.test".into())
                    }
                    _ => None,
                }
            })
            .unwrap()
            .unwrap();
        assert_eq!(client.endpoint, "https://api.openai.com/v1/moderations");
        assert!(MODEL.starts_with("omni-moderation-"));
        let public: SocketAddr = "192.0.2.1:80".parse().unwrap();
        assert!(OpenAiModeration::loopback(key.0.clone(), public, TIMEOUT).is_err());
        assert!(TIMEOUT < EvaluationSettings::default().lease_duration);
    }

    #[test]
    fn the_key_is_required_private_and_only_read_when_selected() {
        for evaluator in ["mock", "manual"] {
            let built =
                OpenAiModeration::from_lookup(Profile::Production, &settings(evaluator), |_| {
                    panic!("nothing is read without the opt-in")
                });
            assert!(built.unwrap().is_none());
        }
        let on = settings("openai-moderation");
        let error = |get: &dyn Fn(&str) -> Option<String>| {
            OpenAiModeration::from_lookup(Profile::Production, &on, get)
                .err()
                .unwrap()
        };
        assert!(error(&|_| None).contains("missing"));
        let inline = error(&|name| (name == "VINK_OPENAI_API_KEY").then(|| "sk-inline".into()));
        assert!(inline.contains("not accepted") && !inline.contains("sk-inline"));
        for (content, mode) in [
            ("sk-fixture_key", 0o644),
            ("", 0o600),
            ("re_other", 0o600),
            ("sk-a\nsk-b", 0o600),
        ] {
            let key = KeyFile::new(content, mode);
            let path = key.0.to_str().unwrap().to_owned();
            let message = error(&|name| (name == KEY_FILE_VARIABLE).then(|| path.clone()));
            assert!(message.starts_with(KEY_FILE_VARIABLE), "{message}");
            assert!(content.is_empty() || !message.contains(content));
        }
    }

    #[tokio::test]
    async fn the_proxy_only_gets_a_tunnel_to_openai() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let key = KeyFile::new("sk-fixture_key", 0o600);
        let path = key.0.to_str().unwrap().to_owned();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let seen = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut head = vec![0; 4096];
            let read = stream.read(&mut head).await.unwrap();
            stream
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n")
                .await
                .unwrap();
            String::from_utf8(head[..read].to_vec()).unwrap()
        });
        let build = |proxy: String| {
            OpenAiModeration::from_lookup(
                Profile::Production,
                &settings("openai-moderation"),
                |name| match name {
                    KEY_FILE_VARIABLE => Some(path.clone()),
                    PROXY_VARIABLE => Some(proxy.clone()),
                    _ => None,
                },
            )
        };
        let client = build(format!("http://{address}")).unwrap().unwrap();
        let text = SubmittedText {
            title: "Mưa".into(),
            source: "Thơ.".into(),
        };
        let answer = client.moderate(Uuid::now_v7(), async { Some(text) }).await;
        assert_eq!(answer.outcome(), EvaluatorOutcome::ProviderError);
        let head = seen.await.unwrap();
        assert!(
            head.starts_with("CONNECT api.openai.com:443 "),
            "only a tunnel is asked for"
        );
        assert!(!head.contains("sk-fixture_key") && !head.contains("Mưa"));
        for bad in [
            "https://proxy:3128",
            "http://user:pw@proxy:3128",
            "http://proxy:3128/x",
            "http://proxy",
        ] {
            let error = build(bad.into()).err().unwrap();
            assert!(error.starts_with(PROXY_VARIABLE), "{error}");
        }
        assert!(
            build(String::new()).is_err(),
            "production cannot bypass the proxy"
        );
    }

    #[tokio::test]
    async fn a_tunnel_without_tls_cannot_read_a_submission() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let key = KeyFile::new("sk-fixture_key", 0o600);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(stream.read_u8().await.unwrap());
            }
            assert!(request.starts_with(b"CONNECT api.openai.com:443 "));
            stream
                .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                .await
                .unwrap();
            assert_eq!(stream.read_u8().await.unwrap(), 0x16); // TLS handshake
            stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await.unwrap();
        });
        let client = OpenAiModeration::from_lookup(
            Profile::Production,
            &settings("openai-moderation"),
            |name| match name {
                KEY_FILE_VARIABLE => Some(key.0.to_string_lossy().into_owned()),
                PROXY_VARIABLE => Some(proxy.clone()),
                _ => None,
            },
        )
        .unwrap()
        .unwrap();
        let answer = client
            .moderate(Uuid::now_v7(), async {
                panic!("authority polled before TLS")
            })
            .await;
        assert_eq!(answer.outcome(), EvaluatorOutcome::ProviderError);
        server.await.unwrap();
    }

    #[tokio::test]
    async fn authority_lost_after_connect_sends_no_request() {
        let key = KeyFile::new("sk-fixture_key", 0o600);
        let (address, seen) = provider(StatusCode::OK, String::new(), Duration::ZERO).await;
        let client = OpenAiModeration::loopback(key.0.clone(), address, TIMEOUT).unwrap();
        let answer = client.moderate(Uuid::now_v7(), async { None }).await;
        assert_eq!(answer.outcome(), EvaluatorOutcome::ProviderError);
        assert!(seen.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn clean_text_approves_with_the_pinned_request() {
        let body = json!({"id": "modr-1", "model": "omni-moderation-2024-09-26",
                          "results": [result(false, false)]});
        let (outcome, seen) = ask(StatusCode::OK, body.to_string()).await;
        assert_eq!(outcome, EvaluatorOutcome::Approve);
        let seen = seen.lock().unwrap();
        let (path, headers, sent) = &seen[0];
        assert_eq!(seen.len(), 1);
        assert_eq!(path, "/v1/moderations");
        assert_eq!(headers[AUTHORIZATION], "Bearer sk-fixture_key");
        // Exactly the model and the text: no work, author or job id leaves Vink.
        assert_eq!(
            *sent,
            json!({"model": MODEL, "input": ["Mưa\n\nDòng thơ.\n\nDòng sau."]})
        );
    }

    #[tokio::test]
    async fn anything_but_a_clean_complete_answer_never_approves() {
        use EvaluatorOutcome::{InvalidOutput, ProviderError, Uncertain};
        let ok = StatusCode::OK;
        let one =
            |part: Value| json!({"id":"modr-1", "model":MODEL, "results": [part] }).to_string();
        for (status, body, expected) in [
            (ok, one(result(true, true)), Uncertain),
            (ok, one(result(true, false)), Uncertain),
            (ok, one(result(false, true)), Uncertain),
            (ok, json!({"id":"modr-1", "model":MODEL, "results": []}).to_string(), InvalidOutput),
            (
                ok,
                json!({"id":"modr-1", "model":MODEL, "results": [result(false, false), result(false, false)]}).to_string(),
                InvalidOutput,
            ),
            (
                ok,
                one(json!({"flagged": false, "categories": {}})),
                InvalidOutput,
            ),
            (
                ok,
                one(json!({"categories": {"sexual": false}})),
                InvalidOutput,
            ),
            (
                ok,
                one(json!({"flagged":false, "categories":{"violence":null}})),
                InvalidOutput,
            ),
            (
                ok,
                one(json!({"flagged":false, "categories":{"other":false}})),
                InvalidOutput,
            ),
            (
                ok,
                one(result(false, false))
                    .replace("\"sexual\":false", "\"sexual\":true,\"sexual\":false"),
                InvalidOutput,
            ),
            (
                StatusCode::PARTIAL_CONTENT,
                one(result(false, false)),
                ProviderError,
            ),
            (
                ok,
                one(result(false, false)).replace(MODEL, "other-model"),
                InvalidOutput,
            ),
            (ok, "approve".into(), InvalidOutput),
            (ok, "x".repeat(MAX_BODY + 1), ProviderError),
            (
                StatusCode::UNAUTHORIZED,
                one(result(false, false)),
                ProviderError,
            ),
            (
                StatusCode::TOO_MANY_REQUESTS,
                one(result(false, false)),
                ProviderError,
            ),
            (
                StatusCode::TEMPORARY_REDIRECT,
                one(result(false, false)),
                ProviderError,
            ),
            (StatusCode::BAD_GATEWAY, String::new(), ProviderError),
        ] {
            let (outcome, seen) = ask(status, body).await;
            assert_eq!(outcome, expected, "{status}");
            assert_eq!(seen.lock().unwrap().len(), 1, "no redirect or inner retry");
        }
    }

    #[tokio::test]
    async fn a_slow_provider_is_a_timeout_and_a_removed_key_sends_nothing() {
        let key = KeyFile::new("sk-fixture_key", 0o600);
        let (address, seen) = provider(StatusCode::OK, String::new(), Duration::from_secs(5)).await;
        let client =
            OpenAiModeration::loopback(key.0.clone(), address, Duration::from_millis(200)).unwrap();
        let text = SubmittedText {
            title: "Mưa".into(),
            source: "Thơ.".into(),
        };
        let slow = client.moderate(Uuid::now_v7(), async { Some(text) }).await;
        assert_eq!(slow.outcome(), EvaluatorOutcome::Timeout);
        drop(key);
        let sent = seen.lock().unwrap().len();
        let gone = client
            .moderate(Uuid::now_v7(), async { panic!("missing key") })
            .await;
        assert_eq!(gone.outcome(), EvaluatorOutcome::ProviderError);
        assert_eq!(seen.lock().unwrap().len(), sent);
    }

    #[test]
    fn long_vietnamese_text_is_split_without_losing_a_character() {
        let verse = "Đêm nghiêng qua cửa sổ, gió ngủ quên.\n".repeat(900);
        let unbroken = "ữ".repeat(PART_CHARS * 2 + 5);
        for source in [verse.as_str(), unbroken.as_str(), ""] {
            let parts = parts("Tựa đề", source);
            assert_eq!(parts.concat(), format!("Tựa đề\n\n{source}"));
            assert!(parts.iter().all(|part| part.chars().count() <= PART_CHARS));
            assert!(parts.iter().all(|part| !part.is_empty()));
        }
        assert!(parts("Tựa đề", &verse)[0].ends_with('\n'));
    }
}
