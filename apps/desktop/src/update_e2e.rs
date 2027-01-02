//! End-to-end update tests over a loopback TLS server with isolated test
//! trust material.
//!
//! Every signing key, certificate fixture, manifest and artifact used here is
//! test-only and ephemeral: Ed25519 keys are generated in memory per test and
//! the TLS certificate under `tests/fixtures/` is valid only for loopback
//! `127.0.0.1`. No production key, feed URL, credential or trust anchor appears
//! in this file, and every installation is written into a `tempfile` directory
//! that is removed when the test ends.
//!
//! The tests drive the same client pipeline used by the desktop shell:
//! [`update_task::check_update_with_trust`] fetches the signed manifest over
//! HTTPS, verifies it against a bootstrapped trust root, enforces freshness,
//! channel/platform/architecture binding, replay protection and version
//! comparison; [`update_task::download_and_install_with_client`] streams the
//! artifact to a resumable `.part` file, verifies size and SHA-256, then
//! installs transactionally with a bounded health probe and rollback.

#![allow(clippy::disallowed_methods)] // Tests re-read the small disposable artifacts they created.

use std::fs;
use std::io::Write as _;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use updater::download::CancellationToken;
use updater::transaction::{self, JournalPhase, RecoveryOutcome, UpdateJournal, error_category};
use updater::trust::{self, KeyRole, TrustRootMetadata, TrustedKey, VerifiedRoot};
use updater::{Arch, Artifact, Channel, Platform, UpdateError, UpdateManifest};

use crate::app::{
    UpdateCheckResult, UpdateDownloadOutcome, UpdateFlowError, UpdateOffer, UpdateProblem,
};
use crate::update_task::{self, DownloadTask, TrustCheckContext, UPDATE_PHASE_DOWNLOAD};

// Test-only loopback TLS material, copied from `crates/model-manager` fixtures.
const TEST_CA_PEM: &str = include_str!("../tests/fixtures/ca-cert.pem");
const TEST_CERT_PEM: &str = include_str!("../tests/fixtures/test-cert.pem");
const TEST_KEY_PEM: &str = include_str!("../tests/fixtures/test-key.pem");
const TEST_ETAG: &str = "\"v1\"";
const TEST_LAST_MODIFIED: &str = "Wed, 01 Jan 2026 00:00:00 GMT";

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a current-thread tokio runtime")
        .block_on(future)
}

fn now_unix() -> i64 {
    updater::now_unix_seconds()
}

fn timestamp(unix: i64) -> String {
    updater::format_utc_timestamp(unix).expect("a representable UTC timestamp")
}

fn host_platform() -> Platform {
    Platform::current().expect("the test host has a supported platform")
}

fn host_arch() -> Arch {
    Arch::current().expect("the test host has a supported architecture")
}

fn other_platform() -> Platform {
    if host_platform() == Platform::Linux {
        Platform::Windows
    } else {
        Platform::Linux
    }
}

fn other_arch() -> Arch {
    if host_arch() == Arch::X8664 {
        Arch::Aarch64
    } else {
        Arch::X8664
    }
}

fn target_file_name() -> &'static str {
    if cfg!(windows) {
        "subtitle-edit-desktop.cmd"
    } else {
        "subtitle-edit-desktop"
    }
}

fn staged_path(target: &Path) -> PathBuf {
    let mut name = target
        .file_name()
        .expect("the target has a file name")
        .to_os_string();
    name.push(".update-staged");
    target.with_file_name(name)
}

fn write_target(target: &Path, bytes: &[u8]) {
    fs::write(target, bytes).expect("the fixture executable is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(target, fs::Permissions::from_mode(0o755))
            .expect("the fixture executable is marked executable");
    }
}

/// Health-probe behaviour compiled into a disposable fixture executable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HealthMode {
    Ok,
    WrongVersion,
    ConfigFalse,
    ExitFailure,
    InvalidJson,
}

/// Build a raw executable-script artifact for the host platform.
///
/// On Windows this is a `.cmd` batch file executed by `cmd /C`; elsewhere it is
/// a `#!/bin/sh` script. `padding_bytes` appends comment lines after the exit
/// so streaming, pause and resume tests have a realistically sized payload;
/// the script exits before the padding is ever interpreted.
fn script_for(version: &str, health: HealthMode, padding_bytes: usize) -> Vec<u8> {
    let ok_report =
        format!("{{\"status\":\"ok\",\"version\":\"{version}\",\"config_loaded\":true}}");
    let config_false =
        format!("{{\"status\":\"ok\",\"version\":\"{version}\",\"config_loaded\":false}}");
    #[cfg(windows)]
    let mut text = match health {
        HealthMode::Ok => format!("@echo off\r\necho {ok_report}\r\nexit /b 0\r\n"),
        HealthMode::WrongVersion => {
            "@echo off\r\necho {\"status\":\"ok\",\"version\":\"9.9.9\",\"config_loaded\":true}\r\nexit /b 0\r\n"
                .to_string()
        }
        HealthMode::ConfigFalse => format!("@echo off\r\necho {config_false}\r\nexit /b 0\r\n"),
        HealthMode::ExitFailure => "@echo off\r\nexit /b 3\r\n".to_string(),
        HealthMode::InvalidJson => "@echo off\r\necho not-json\r\nexit /b 0\r\n".to_string(),
    };
    #[cfg(not(windows))]
    let mut text = match health {
        HealthMode::Ok => format!("#!/bin/sh\necho '{ok_report}'\nexit 0\n"),
        HealthMode::WrongVersion => {
            "#!/bin/sh\necho '{\"status\":\"ok\",\"version\":\"9.9.9\",\"config_loaded\":true}'\nexit 0\n"
                .to_string()
        }
        HealthMode::ConfigFalse => format!("#!/bin/sh\necho '{config_false}'\nexit 0\n"),
        HealthMode::ExitFailure => "#!/bin/sh\nexit 3\n".to_string(),
        HealthMode::InvalidJson => "#!/bin/sh\necho 'not-json'\nexit 0\n".to_string(),
    };
    let mut index = 0usize;
    while text.len() < padding_bytes {
        #[cfg(windows)]
        text.push_str(&format!(
            "rem pad-{index:04}-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\r\n"
        ));
        #[cfg(not(windows))]
        text.push_str(&format!(
            "# pad-{index:04}-xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n"
        ));
        index += 1;
    }
    text.into_bytes()
}

// ---------------------------------------------------------------------------
// Loopback TLS update feed
// ---------------------------------------------------------------------------

fn pem_der(pem: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    let body: String = pem
        .lines()
        .filter(|line| !line.trim_start().starts_with("-----"))
        .collect();
    for byte in body.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1u32 << bits) - 1;
        }
    }
    out
}

fn server_tls_config() -> Arc<rustls::ServerConfig> {
    use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

    let certificate = CertificateDer::from(pem_der(TEST_CERT_PEM));
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(pem_der(TEST_KEY_PEM)));
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports the default protocol versions")
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .expect("the test certificate and key form a valid server config");
    Arc::new(config)
}

/// One request as the server observed it on the wire.
#[derive(Clone, Debug, PartialEq, Eq)]
struct RecordedRequest {
    path: String,
    range: Option<String>,
    if_range: Option<String>,
}

/// How the server treats artifact requests. Each variant models one real feed
/// behaviour or hostile/broken server response.
#[derive(Clone, Debug)]
enum ArtifactBehavior {
    HonorRange { throttle: Option<(usize, Duration)> },
    AlwaysFull,
    RejectRange,
    BadContentRange,
    TamperByte,
    DeclaredShort(usize),
    TruncateOnce { cut: usize, served: bool },
}

struct ServerState {
    root_document: Vec<u8>,
    manifest: Vec<u8>,
    manifest_status: u16,
    artifact: Vec<u8>,
    behavior: ArtifactBehavior,
    etag: Option<String>,
    last_modified: Option<String>,
    requests: Vec<RecordedRequest>,
}

struct ResponsePlan {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    declared_length: usize,
    write_limit: Option<usize>,
    throttle: Option<(usize, Duration)>,
}

impl ResponsePlan {
    fn new(status: u16, body: Vec<u8>) -> Self {
        let len = body.len();
        Self {
            status,
            headers: Vec::new(),
            body,
            declared_length: len,
            write_limit: None,
            throttle: None,
        }
    }

    fn empty(status: u16) -> Self {
        Self::new(status, Vec::new())
    }

    fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    fn declared_length(mut self, len: usize) -> Self {
        self.declared_length = len;
        self
    }

    fn write_limit(mut self, limit: usize) -> Self {
        self.write_limit = Some(limit);
        self
    }

    fn throttle(mut self, throttle: Option<(usize, Duration)>) -> Self {
        self.throttle = throttle;
        self
    }
}

/// A loopback HTTPS feed server with a route for root metadata, a signed
/// manifest, and an artifact whose framing and transfer behaviour can be
/// changed mid-test.
struct TestServer {
    base_url: String,
    state: Arc<Mutex<ServerState>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    connections: Arc<AtomicUsize>,
}

impl TestServer {
    fn start(artifact: Vec<u8>) -> Self {
        Self::start_with_manifest(Vec::new(), artifact)
    }

    fn start_with_manifest(manifest: Vec<u8>, artifact: Vec<u8>) -> Self {
        let config = server_tls_config();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        listener
            .set_nonblocking(true)
            .expect("the listener can be polled");
        let port = listener.local_addr().expect("a local address").port();
        let state = Arc::new(Mutex::new(ServerState {
            root_document: Vec::new(),
            manifest,
            manifest_status: 200,
            artifact,
            behavior: ArtifactBehavior::HonorRange { throttle: None },
            etag: Some(TEST_ETAG.to_string()),
            last_modified: Some(TEST_LAST_MODIFIED.to_string()),
            requests: Vec::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let connections = Arc::new(AtomicUsize::new(0));
        let thread_state = Arc::clone(&state);
        let thread_stop = Arc::clone(&stop);
        let thread_connections = Arc::clone(&connections);
        let thread = std::thread::spawn(move || {
            loop {
                if thread_stop.load(Ordering::Relaxed) {
                    break;
                }
                match listener.accept() {
                    Ok((stream, _)) => {
                        // Accepted sockets inherit non-blocking mode on some
                        // platforms; the TLS handler wants blocking I/O.
                        if stream.set_nonblocking(false).is_err() {
                            continue;
                        }
                        thread_connections.fetch_add(1, Ordering::Relaxed);
                        let config = Arc::clone(&config);
                        let state = Arc::clone(&thread_state);
                        std::thread::spawn(move || serve_connection(stream, config, state));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base_url: format!("https://127.0.0.1:{port}"),
            state,
            stop,
            thread: Some(thread),
            connections,
        }
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn manifest_url(&self) -> String {
        format!("{}/manifest.json", self.base_url)
    }

    fn artifact_url(&self) -> String {
        format!("{}/artifact", self.base_url)
    }

    fn root_url(&self) -> String {
        format!("{}/root.json", self.base_url)
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, ServerState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn set_manifest(&self, manifest: Vec<u8>) {
        self.lock_state().manifest = manifest;
    }

    fn set_manifest_status(&self, status: u16) {
        self.lock_state().manifest_status = status;
    }

    fn set_root_document(&self, bytes: Vec<u8>) {
        self.lock_state().root_document = bytes;
    }

    fn set_artifact(&self, bytes: Vec<u8>) {
        self.lock_state().artifact = bytes;
    }

    fn set_behavior(&self, behavior: ArtifactBehavior) {
        self.lock_state().behavior = behavior;
    }

    fn set_etag(&self, etag: Option<&str>) {
        self.lock_state().etag = etag.map(str::to_string);
    }

    fn set_last_modified(&self, value: Option<&str>) {
        self.lock_state().last_modified = value.map(str::to_string);
    }

    fn requests(&self) -> Vec<RecordedRequest> {
        self.lock_state().requests.clone()
    }

    fn manifest_requests(&self) -> Vec<RecordedRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.path == "/manifest.json")
            .collect()
    }

    fn artifact_requests(&self) -> Vec<RecordedRequest> {
        self.requests()
            .into_iter()
            .filter(|request| request.path != "/manifest.json" && request.path != "/root.json")
            .collect()
    }

    fn connection_count(&self) -> usize {
        self.connections.load(Ordering::Relaxed)
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn validator_headers(etag: Option<&str>, last_modified: Option<&str>) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    if let Some(etag) = etag {
        headers.push(("ETag".to_string(), etag.to_string()));
    }
    if let Some(last_modified) = last_modified {
        headers.push(("Last-Modified".to_string(), last_modified.to_string()));
    }
    headers
}

fn with_validators(mut plan: ResponsePlan, validators: &[(String, String)]) -> ResponsePlan {
    plan.headers.extend(validators.iter().cloned());
    plan
}

/// Parse `Range: bytes=N-` (an open-ended request for the suffix from `N`).
fn parse_range_start(value: &str) -> Option<usize> {
    let rest = value.trim().strip_prefix("bytes=")?;
    let start = rest.strip_suffix('-')?;
    start.trim().parse::<usize>().ok()
}

fn plan_manifest(state: &ServerState) -> ResponsePlan {
    if state.manifest_status == 200 {
        ResponsePlan::new(200, state.manifest.clone()).header("Content-Type", "application/json")
    } else {
        ResponsePlan::new(state.manifest_status, b"error".to_vec())
    }
}

fn plan_artifact(
    state: &mut ServerState,
    range: Option<&str>,
    if_range: Option<&str>,
) -> ResponsePlan {
    let artifact = state.artifact.clone();
    let etag = state.etag.clone();
    let last_modified = state.last_modified.clone();
    let validators = validator_headers(etag.as_deref(), last_modified.as_deref());
    let behavior = state.behavior.clone();
    if let ArtifactBehavior::TruncateOnce { cut, served: false } = behavior {
        state.behavior = ArtifactBehavior::TruncateOnce { cut, served: true };
        let length = artifact.len();
        let plan = ResponsePlan::new(200, artifact)
            .write_limit(cut.min(length))
            .declared_length(length);
        return with_validators(plan, &validators);
    }
    let behavior = match behavior {
        ArtifactBehavior::TruncateOnce { .. } => ArtifactBehavior::HonorRange { throttle: None },
        other => other,
    };
    let start = range.and_then(parse_range_start);
    let length = artifact.len();
    match behavior {
        ArtifactBehavior::HonorRange { throttle } => {
            if let Some(offset) = start {
                if offset >= length {
                    return ResponsePlan::empty(416)
                        .header("Content-Range", format!("bytes */{length}"));
                }
                let current = etag.as_deref().or(last_modified.as_deref());
                let validator_matches = match (if_range, current) {
                    (Some(requested), Some(current)) => requested == current,
                    (Some(_), None) => false,
                    (None, _) => true,
                };
                if !validator_matches {
                    let plan = ResponsePlan::new(200, artifact).throttle(throttle);
                    return with_validators(plan, &validators);
                }
                let slice = artifact[offset..].to_vec();
                let plan = ResponsePlan::new(206, slice)
                    .header(
                        "Content-Range",
                        format!("bytes {offset}-{}/{length}", length - 1),
                    )
                    .throttle(throttle);
                return with_validators(plan, &validators);
            }
            let plan = ResponsePlan::new(200, artifact).throttle(throttle);
            with_validators(plan, &validators)
        }
        ArtifactBehavior::AlwaysFull => {
            with_validators(ResponsePlan::new(200, artifact), &validators)
        }
        ArtifactBehavior::RejectRange => {
            if start.is_some() {
                return ResponsePlan::empty(416)
                    .header("Content-Range", format!("bytes */{length}"));
            }
            with_validators(ResponsePlan::new(200, artifact), &validators)
        }
        ArtifactBehavior::BadContentRange => {
            if let Some(offset) = start {
                if offset >= length {
                    return ResponsePlan::empty(416);
                }
                let slice = artifact[offset..].to_vec();
                let plan = ResponsePlan::new(206, slice)
                    .header("Content-Range", format!("bytes 0-{}/{length}", length - 1));
                return with_validators(plan, &validators);
            }
            with_validators(ResponsePlan::new(200, artifact), &validators)
        }
        ArtifactBehavior::TamperByte => {
            let mut tampered = artifact;
            if let Some(last) = tampered.last_mut() {
                *last ^= 0x5a;
            }
            with_validators(ResponsePlan::new(200, tampered), &validators)
        }
        ArtifactBehavior::DeclaredShort(keep) => {
            let keep = keep.min(length);
            let body = artifact[..keep].to_vec();
            let plan = ResponsePlan::new(200, body).declared_length(keep);
            with_validators(plan, &validators)
        }
        ArtifactBehavior::TruncateOnce { .. } => unreachable!("handled above"),
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        404 => "Not Found",
        416 => "Range Not Satisfiable",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn write_plan(
    tls: &mut rustls::StreamOwned<rustls::ServerConnection, TcpStream>,
    plan: ResponsePlan,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        plan.status,
        reason_phrase(plan.status),
        plan.declared_length
    );
    for (name, value) in &plan.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    tls.write_all(head.as_bytes())?;
    let limit = plan
        .write_limit
        .unwrap_or(plan.body.len())
        .min(plan.body.len());
    let body = &plan.body[..limit];
    match plan.throttle {
        Some((chunk_size, delay)) if chunk_size > 0 => {
            for chunk in body.chunks(chunk_size) {
                tls.write_all(chunk)?;
                tls.flush()?;
                std::thread::sleep(delay);
            }
        }
        _ => tls.write_all(body)?,
    }
    tls.flush()
}

fn serve_connection(
    stream: TcpStream,
    config: Arc<rustls::ServerConfig>,
    state: Arc<Mutex<ServerState>>,
) {
    let Ok(connection) = rustls::ServerConnection::new(config) else {
        return;
    };
    let mut tls = rustls::StreamOwned::new(connection, stream);
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    loop {
        match std::io::Read::read(&mut tls, &mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(read) => {
                request.extend_from_slice(&buffer[..read]);
                if request.windows(4).any(|window| window == b"\r\n\r\n")
                    || request.len() > 16 * 1024
                {
                    break;
                }
            }
        }
    }
    let text = String::from_utf8_lossy(&request);
    let mut lines = text.split("\r\n");
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    if parts.next() != Some("GET") {
        return;
    }
    let target = parts.next().unwrap_or("/");
    let path = target.split('?').next().unwrap_or("/").to_string();
    let mut headers = std::collections::BTreeMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }
    let recorded = RecordedRequest {
        path: path.clone(),
        range: headers.get("range").cloned(),
        if_range: headers.get("if-range").cloned(),
    };
    let plan = {
        let mut guard = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.requests.push(recorded);
        if path == "/root.json" {
            if guard.root_document.is_empty() {
                ResponsePlan::empty(404)
            } else {
                ResponsePlan::new(200, guard.root_document.clone())
                    .header("Content-Type", "application/json")
            }
        } else if path == "/manifest.json" {
            plan_manifest(&guard)
        } else if path == "/missing" {
            ResponsePlan::empty(404)
        } else {
            let range = headers.get("range").map(String::as_str);
            let if_range = headers.get("if-range").map(String::as_str);
            plan_artifact(&mut guard, range, if_range)
        }
    };
    let _ = write_plan(&mut tls, plan);
}

/// A client that trusts exactly the loopback test certificate and otherwise
/// uses the production builder (HTTPS-only, bounded redirects and timeouts).
fn test_client() -> reqwest::Client {
    let certificate =
        reqwest::Certificate::from_pem(TEST_CA_PEM.as_bytes()).expect("the test CA parses");
    update_task::https_client_builder()
        .add_root_certificate(certificate)
        .build()
        .expect("a client with the test root builds")
}

/// A production-configured client with no test root: the loopback certificate
/// must fail normal TLS validation.
fn untrusted_client() -> reqwest::Client {
    update_task::https_client_builder()
        .build()
        .expect("a default client builds")
}

// ---------------------------------------------------------------------------
// Ephemeral test trust material and manifest builders
// ---------------------------------------------------------------------------

fn key_entry(key_id: &str, public_key: &str, role: KeyRole, now: i64) -> TrustedKey {
    TrustedKey {
        key_id: key_id.to_string(),
        public_key: public_key.to_string(),
        role,
        not_before: timestamp(now - 24 * 60 * 60),
        not_after: timestamp(now + 180 * 24 * 60 * 60),
    }
}

fn root_metadata(
    now: i64,
    version: u64,
    keys: Vec<TrustedKey>,
    revoked_key_ids: Vec<String>,
) -> TrustRootMetadata {
    TrustRootMetadata {
        schema: trust::TRUST_POLICY_SCHEMA,
        root_version: version,
        issued_at: timestamp(now - 60 * 60),
        expires_at: timestamp(now + 300 * 24 * 60 * 60),
        threshold: 1,
        online_threshold: 1,
        keys,
        revoked_key_ids,
        revoked_fingerprints: Vec::new(),
        notes: "EPHEMERAL TEST TRUST ROOT - never production material".to_string(),
    }
}

fn pinned_fingerprint(public_key: &str) -> String {
    updater::trust_anchor_fingerprint(public_key).expect("the test key fingerprint computes")
}

fn manifest_for(
    version: &str,
    url: &str,
    artifact_bytes: &[u8],
    platform: Platform,
    arch: Arch,
    now: i64,
    key_id: &str,
) -> UpdateManifest {
    UpdateManifest {
        schema: updater::SCHEMA_VERSION,
        version: version.to_string(),
        channel: Channel::Stable,
        published_at: timestamp(now - 60 * 60),
        expires_at: timestamp(now + 30 * 24 * 60 * 60),
        key_id: key_id.to_string(),
        next_trust_anchor: String::new(),
        notes: format!("test-only release {version}"),
        notes_url: String::new(),
        min_supported_version: String::new(),
        mandatory: false,
        artifacts: vec![Artifact {
            platform,
            arch,
            url: url.to_string(),
            sha256: updater::sha256_hex(artifact_bytes),
            size: artifact_bytes.len() as u64,
            archive: String::new(),
        }],
    }
}

fn sign_manifest(manifest: &UpdateManifest, online_private: &[u8]) -> Vec<u8> {
    let payload = serde_json::to_vec(manifest).expect("the manifest serializes");
    updater::sign_envelope(&payload, online_private).expect("the test manifest signs")
}

/// Ephemeral root and online keys generated fresh for one test.
struct TestAuthority {
    now_unix: i64,
    online_private: Vec<u8>,
    root: VerifiedRoot,
}

impl TestAuthority {
    fn new(now_unix: i64) -> Self {
        let (root_private, root_public) =
            updater::generate_key_pair().expect("ephemeral test root key");
        let (online_private, online_public) =
            updater::generate_key_pair().expect("ephemeral test online key");
        let metadata = root_metadata(
            now_unix,
            1,
            vec![
                key_entry("root-1", &root_public, KeyRole::Root, now_unix),
                key_entry("online-1", &online_public, KeyRole::Online, now_unix),
            ],
            Vec::new(),
        );
        let envelope =
            trust::sign_root_metadata(&metadata, &[&root_private]).expect("test root envelope");
        let root =
            trust::bootstrap_trust_root(&envelope, &[pinned_fingerprint(&root_public)], now_unix)
                .expect("the test root bootstraps against its pinned fingerprint");
        Self {
            now_unix,
            online_private,
            root,
        }
    }

    fn manifest(&self, version: &str, url: &str, artifact: &[u8]) -> UpdateManifest {
        manifest_for(
            version,
            url,
            artifact,
            host_platform(),
            host_arch(),
            self.now_unix,
            "online-1",
        )
    }

    fn envelope(&self, manifest: &UpdateManifest) -> Vec<u8> {
        sign_manifest(manifest, &self.online_private)
    }
}

async fn check_feed_async(
    client: &reqwest::Client,
    server: &TestServer,
    root: &VerifiedRoot,
    replay_path: &Path,
    current_version: &str,
    now: i64,
) -> UpdateCheckResult {
    update_task::check_update_with_trust(
        client,
        TrustCheckContext {
            url: server.manifest_url(),
            root,
            replay_state_path: replay_path,
            current_version: current_version.to_string(),
            channel: Channel::Stable,
            platform: host_platform(),
            arch: host_arch(),
            now_unix: now,
        },
        CancellationToken::new(),
    )
    .await
}

fn check_feed(
    client: &reqwest::Client,
    server: &TestServer,
    root: &VerifiedRoot,
    replay_path: &Path,
    current_version: &str,
    now: i64,
) -> UpdateCheckResult {
    block_on(check_feed_async(
        client,
        server,
        root,
        replay_path,
        current_version,
        now,
    ))
}

fn expect_offer(result: UpdateCheckResult) -> UpdateOffer {
    match result {
        Ok(Some(offer)) => offer,
        other => panic!("expected a verified update offer, got {other:?}"),
    }
}

fn expect_check_problem(result: UpdateCheckResult, label: &str) -> UpdateProblem {
    match result {
        Err(UpdateFlowError::Updater(problem)) => problem,
        other => panic!("{label}: expected an updater rejection, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Download harness
// ---------------------------------------------------------------------------

struct Signals {
    cancel: CancellationToken,
    pause: Arc<AtomicBool>,
    progress: Arc<AtomicU64>,
    phase: Arc<AtomicU8>,
}

impl Signals {
    fn new() -> Self {
        Self {
            cancel: CancellationToken::new(),
            pause: Arc::new(AtomicBool::new(false)),
            progress: Arc::new(AtomicU64::new(0)),
            phase: Arc::new(AtomicU8::new(UPDATE_PHASE_DOWNLOAD)),
        }
    }

    fn task(
        &self,
        target: &Path,
        version: &str,
        artifact: &Artifact,
        generation: u64,
    ) -> DownloadTask {
        DownloadTask {
            target: target.to_path_buf(),
            version: version.to_string(),
            artifact: artifact.clone(),
            generation,
            cancel: self.cancel.clone(),
            pause: Arc::clone(&self.pause),
            progress: Arc::clone(&self.progress),
            phase: Arc::clone(&self.phase),
            task_error: "the update task did not finish".to_string(),
        }
    }
}

fn download(
    client: &reqwest::Client,
    signals: &Signals,
    target: &Path,
    version: &str,
    artifact: &Artifact,
    generation: u64,
) -> UpdateDownloadOutcome {
    block_on(update_task::download_and_install_with_client(
        client,
        signals.task(target, version, artifact, generation),
    ))
}

fn expect_installed(outcome: UpdateDownloadOutcome, label: &str) -> PathBuf {
    match outcome {
        UpdateDownloadOutcome::Installed(backup) => backup,
        other => panic!("{label}: expected an installed update, got {other:?}"),
    }
}

fn expect_failed(outcome: UpdateDownloadOutcome, label: &str) -> (UpdateProblem, u64) {
    match outcome {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::Updater(problem),
            resumable_bytes,
        } => (problem, resumable_bytes),
        other => panic!("{label}: expected a structured updater failure, got {other:?}"),
    }
}

fn assert_no_download_remnants(target: &Path) {
    let part = update_task::update_part_path(target);
    assert!(!part.exists(), "partial artifact must not remain: {part:?}");
    assert!(
        !updater::download::has_download_metadata(&part),
        "partial metadata must not remain"
    );
    assert!(
        !staged_path(target).exists(),
        "staged artifact must not remain"
    );
}

fn assert_no_transaction_remnants(target: &Path) {
    assert_no_download_remnants(target);
    assert!(
        !updater::rollback_backup_path(target).exists(),
        "unexpected rollback backup"
    );
    assert!(
        !updater::pending_update_path(target).exists(),
        "unexpected pending marker"
    );
}

fn install_fixture(workspace: &Path, name: &str) -> (PathBuf, PathBuf, Vec<u8>) {
    let directory = workspace.join(name);
    fs::create_dir_all(&directory).expect("fixture directory");
    let target = directory.join(target_file_name());
    let old = script_for("0.1.0", HealthMode::Ok, 0);
    write_target(&target, &old);
    (directory, target, old)
}

fn replay_for(workspace: &Path, name: &str) -> PathBuf {
    workspace.join(format!("replay-{name}.json"))
}

// ---------------------------------------------------------------------------
// Complete success scenario
// ---------------------------------------------------------------------------

#[test]
fn signed_feed_updates_disposable_install_end_to_end() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let new_artifact = script_for("0.2.0", HealthMode::Ok, 4096);
    let server = TestServer::start(new_artifact.clone());
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), &new_artifact);
    server.set_manifest(authority.envelope(&manifest));
    let client = test_client();

    // Step 1: disposable old installation.
    let (install_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let old_report =
        transaction::run_binary_health_check(&target, "0.1.0", Duration::from_secs(10))
            .expect("the old installation is healthy before updating");
    assert_eq!(old_report.version, "0.1.0");

    // Steps 2-9: signed manifest check over TLS with trust-root verification.
    assert!(server.base_url().starts_with("https://127.0.0.1:"));
    let replay_path = replay_for(workspace.path(), "success");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_path,
        "0.1.0",
        now,
    ));
    assert_eq!(offer.version, "0.2.0");
    assert_eq!(offer.artifact.url, server.artifact_url());
    assert_eq!(offer.artifact.sha256, updater::sha256_hex(&new_artifact));
    assert_eq!(offer.artifact.size, new_artifact.len() as u64);
    assert!(!offer.mandatory);
    let replay = trust::load_replay_state(&replay_path)
        .expect("replay state loads")
        .expect("a verified manifest is recorded");
    assert_eq!(replay.version, "0.2.0");
    assert_eq!(replay.payload_sha256.len(), 64);

    // Steps 10-15: streamed download, digest/size verification, staging, apply.
    let signals = Signals::new();
    let outcome = download(
        &client,
        &signals,
        &target,
        &offer.version,
        &offer.artifact,
        7,
    );
    let backup = expect_installed(outcome, "signed feed update");
    assert_eq!(backup, updater::rollback_backup_path(&target));
    assert_eq!(signals.phase.load(Ordering::Relaxed), 1);
    assert_eq!(fs::read(&target).expect("installed target"), new_artifact);
    assert_eq!(fs::read(&backup).expect("backup"), old_artifact);
    assert!(updater::pending_update_path(&target).exists());
    assert!(!staged_path(&target).exists());

    // Step 16: the installed executable answers the bounded health probe.
    let report = transaction::run_binary_health_check(&target, "0.2.0", Duration::from_secs(10))
        .expect("the installed update is healthy");
    assert_eq!(report.version, "0.2.0");
    assert!(report.config_loaded);

    let journal: UpdateJournal = transaction::read_update_journal(&target)
        .expect("journal reads")
        .expect("transactional install wrote a journal");
    assert_eq!(journal.phase, JournalPhase::AwaitingHealth);
    assert_eq!(journal.generation, 7);
    assert_eq!(journal.version, "0.2.0");
    assert_eq!(
        journal.previous_sha256.as_deref(),
        Some(updater::sha256_hex(&old_artifact).as_str())
    );
    assert_eq!(journal.backup_sha256, journal.previous_sha256);
    let phases: Vec<JournalPhase> = journal
        .transitions
        .iter()
        .map(|entry| entry.phase)
        .collect();
    assert_eq!(
        phases,
        vec![
            JournalPhase::Prepared,
            JournalPhase::Staged,
            JournalPhase::Applying,
            JournalPhase::AwaitingHealth,
        ]
    );

    // Steps 17-18: confirm the healthy trial and discard the verified backup.
    let confirmed = transaction::confirm_transactional(&target, now + 5)
        .expect("confirmation succeeds")
        .expect("a journal exists");
    assert_eq!(confirmed.phase, JournalPhase::Committed);
    assert_eq!(
        confirmed.transitions.last().map(|entry| entry.phase),
        Some(JournalPhase::Committed)
    );
    assert!(!backup.exists(), "confirmed update discards the backup");
    assert!(!updater::pending_update_path(&target).exists());
    assert_no_transaction_remnants(&target);
    let again = transaction::confirm_transactional(&target, now + 6)
        .expect("second confirmation is idempotent")
        .expect("the committed journal remains");
    assert_eq!(again.phase, JournalPhase::Committed);
    assert_eq!(
        again.transitions.len(),
        confirmed.transitions.len(),
        "idempotent confirmation adds no transitions"
    );

    // Step 19: final state, diagnostics and observed network trace.
    assert_eq!(fs::read(&target).expect("final target"), new_artifact);
    assert_eq!(
        transaction::run_binary_health_check(&target, "0.2.0", Duration::from_secs(10))
            .expect("final version is healthy")
            .version,
        "0.2.0"
    );
    let diagnostics = transaction::collect_diagnostics(&target)
        .expect("diagnostics collect")
        .expect("diagnostics exist");
    assert_eq!(diagnostics.phase, JournalPhase::Committed);
    assert_eq!(diagnostics.generation, 7);
    assert_eq!(
        diagnostics.platform,
        format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
    );
    let line = diagnostics.to_log_line();
    assert!(line.contains("phase=committed"), "{line}");
    assert!(line.contains("generation=7"), "{line}");
    assert!(line.contains("version=0.2.0"), "{line}");
    assert!(
        !line.contains("password") && !line.contains("secret"),
        "{line}"
    );

    let mut names: Vec<String> = fs::read_dir(&install_dir)
        .expect("install dir lists")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    names.sort();
    let mut expected = vec![
        target_file_name().to_string(),
        format!("{}.update-journal.json", target_file_name()),
    ];
    expected.sort();
    assert_eq!(
        names, expected,
        "no staging, backup, part, lock or marker files remain"
    );

    let requests = server.requests();
    assert_eq!(
        requests.len(),
        2,
        "one manifest request and one artifact request"
    );
    assert_eq!(server.manifest_requests().len(), 1);
    assert_eq!(server.manifest_requests()[0].path, "/manifest.json");
    assert_eq!(requests[0].path, "/manifest.json");
    assert_eq!(requests[0].range, None);
    assert!(requests[1].path.starts_with("/artifact"));
    assert_eq!(requests[1].range, None);
    assert!(server.connection_count() >= 2);
}

// ---------------------------------------------------------------------------
// Negative manifest and trust scenarios
// ---------------------------------------------------------------------------

#[test]
fn manifest_and_trust_rejections_never_offer_or_touch_the_installation() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let server = TestServer::start(artifact.clone());
    let client = test_client();
    let (_install_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let good_manifest = authority.manifest("0.2.0", &server.artifact_url(), &artifact);
    let good_envelope = authority.envelope(&good_manifest);

    let assert_untouched = |label: &str| {
        assert_eq!(
            fs::read(&target).expect("target readable"),
            old_artifact,
            "{label}"
        );
        assert!(
            !transaction::update_journal_path(&target).exists(),
            "{label}"
        );
        assert_no_transaction_remnants(&target);
    };

    // Invalid signature: payload of a modified manifest with the signature of
    // the original one.
    let mut modified = good_manifest.clone();
    modified.notes = "tampered release notes".to_string();
    let modified_envelope = authority.envelope(&modified);
    let mut spliced: serde_json::Value =
        serde_json::from_slice(&modified_envelope).expect("envelope JSON");
    let original: serde_json::Value =
        serde_json::from_slice(&good_envelope).expect("envelope JSON");
    spliced["signature"] = original["signature"].clone();
    server.set_manifest(serde_json::to_vec(&spliced).expect("spliced envelope"));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "signature"),
            "0.1.0",
            now,
        ),
        "invalid signature",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidSignature),
        "{problem:?}"
    );
    assert_untouched("invalid signature");

    // Corrupted signature bytes on an otherwise valid envelope fail the same
    // way instead of being treated as an unsigned or partially signed release.
    let mut corrupted_signature: serde_json::Value =
        serde_json::from_slice(&good_envelope).expect("envelope JSON");
    corrupted_signature["signature"] = serde_json::Value::String(
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=="
            .to_string(),
    );
    server.set_manifest(serde_json::to_vec(&corrupted_signature).expect("tampered envelope"));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "signature-bytes"),
            "0.1.0",
            now,
        ),
        "corrupted signature bytes",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidSignature),
        "{problem:?}"
    );

    // Signature by an unknown key claiming the trusted key id.
    let (attacker_private, _attacker_public) =
        updater::generate_key_pair().expect("ephemeral attacker key");
    let forged = sign_manifest(&good_manifest, &attacker_private);
    server.set_manifest(forged);
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "forged"),
            "0.1.0",
            now,
        ),
        "forged signature",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidSignature),
        "{problem:?}"
    );

    // Unknown key id listed in the manifest.
    let mut unknown = good_manifest.clone();
    unknown.key_id = "ghost-key".to_string();
    server.set_manifest(sign_manifest(&unknown, &attacker_private));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "unknown-key"),
            "0.1.0",
            now,
        ),
        "unknown key id",
    );
    assert!(
        matches!(problem, UpdateProblem::UnknownKey { ref key_id } if key_id == "ghost-key"),
        "{problem:?}"
    );

    // Unknown key id bound to a valid signature from that unknown key.
    server.set_manifest(sign_manifest(&unknown, &attacker_private));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "unknown-key-2"),
            "0.1.0",
            now,
        ),
        "unknown signing key",
    );
    assert!(
        matches!(problem, UpdateProblem::UnknownKey { .. }),
        "{problem:?}"
    );

    // Revoked online key in a verified root.
    let (revoked_root_private, revoked_root_public) =
        updater::generate_key_pair().expect("ephemeral root key");
    let (revoked_online_private, revoked_online_public) =
        updater::generate_key_pair().expect("ephemeral online key");
    let revoked_metadata = root_metadata(
        now,
        1,
        vec![
            key_entry("root-revoked", &revoked_root_public, KeyRole::Root, now),
            key_entry(
                "online-revoked",
                &revoked_online_public,
                KeyRole::Online,
                now,
            ),
        ],
        vec!["online-revoked".to_string()],
    );
    let revoked_envelope = trust::sign_root_metadata(&revoked_metadata, &[&revoked_root_private])
        .expect("root envelope");
    let revoked_root = trust::bootstrap_trust_root(
        &revoked_envelope,
        &[pinned_fingerprint(&revoked_root_public)],
        now,
    )
    .expect("root with a revoked online key still bootstraps");
    let revoked_manifest = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "online-revoked",
    );
    server.set_manifest(sign_manifest(&revoked_manifest, &revoked_online_private));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &revoked_root,
            &replay_for(workspace.path(), "revoked"),
            "0.1.0",
            now,
        ),
        "revoked key",
    );
    assert!(
        matches!(problem, UpdateProblem::KeyRevoked { ref key_id } if key_id == "online-revoked"),
        "{problem:?}"
    );

    // Expired online key.
    let (expired_root_private, expired_root_public) =
        updater::generate_key_pair().expect("ephemeral root key");
    let (expired_online_private, expired_online_public) =
        updater::generate_key_pair().expect("ephemeral online key");
    let expired_metadata = root_metadata(
        now,
        1,
        vec![
            key_entry("root-expired", &expired_root_public, KeyRole::Root, now),
            TrustedKey {
                key_id: "online-expired".to_string(),
                public_key: expired_online_public,
                role: KeyRole::Online,
                not_before: timestamp(now - 3 * 24 * 60 * 60),
                not_after: timestamp(now - 60 * 60),
            },
        ],
        Vec::new(),
    );
    let expired_envelope = trust::sign_root_metadata(&expired_metadata, &[&expired_root_private])
        .expect("root envelope");
    let expired_root = trust::bootstrap_trust_root(
        &expired_envelope,
        &[pinned_fingerprint(&expired_root_public)],
        now,
    )
    .expect("root with an expired online key bootstraps");
    let expired_manifest = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "online-expired",
    );
    server.set_manifest(sign_manifest(&expired_manifest, &expired_online_private));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &expired_root,
            &replay_for(workspace.path(), "expired-key"),
            "0.1.0",
            now,
        ),
        "expired key",
    );
    assert!(
        matches!(problem, UpdateProblem::KeyExpired { ref key_id } if key_id == "online-expired"),
        "{problem:?}"
    );

    // Not-yet-valid online key.
    let (future_root_private, future_root_public) =
        updater::generate_key_pair().expect("ephemeral root key");
    let (future_online_private, future_online_public) =
        updater::generate_key_pair().expect("ephemeral online key");
    let future_metadata = root_metadata(
        now,
        1,
        vec![
            key_entry("root-future", &future_root_public, KeyRole::Root, now),
            TrustedKey {
                key_id: "online-future".to_string(),
                public_key: future_online_public,
                role: KeyRole::Online,
                not_before: timestamp(now + 2 * 24 * 60 * 60),
                not_after: timestamp(now + 100 * 24 * 60 * 60),
            },
        ],
        Vec::new(),
    );
    let future_envelope = trust::sign_root_metadata(&future_metadata, &[&future_root_private])
        .expect("root envelope");
    let future_root = trust::bootstrap_trust_root(
        &future_envelope,
        &[pinned_fingerprint(&future_root_public)],
        now,
    )
    .expect("root bootstraps");
    let future_manifest = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "online-future",
    );
    server.set_manifest(sign_manifest(&future_manifest, &future_online_private));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &future_root,
            &replay_for(workspace.path(), "future-key"),
            "0.1.0",
            now,
        ),
        "not-yet-valid key",
    );
    assert!(
        matches!(problem, UpdateProblem::KeyNotYetValid { ref key_id } if key_id == "online-future"),
        "{problem:?}"
    );

    // Expired manifest.
    let mut expired_manifest = good_manifest.clone();
    expired_manifest.published_at = timestamp(now - 10 * 24 * 60 * 60);
    expired_manifest.expires_at = timestamp(now - 60 * 60);
    server.set_manifest(authority.envelope(&expired_manifest));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "expired-manifest"),
            "0.1.0",
            now,
        ),
        "expired manifest",
    );
    assert!(
        matches!(problem, UpdateProblem::ManifestExpired { .. }),
        "{problem:?}"
    );

    // Future-dated manifest.
    let mut future = good_manifest.clone();
    future.published_at = timestamp(now + 2 * 24 * 60 * 60);
    future.expires_at = timestamp(now + 30 * 24 * 60 * 60);
    server.set_manifest(authority.envelope(&future));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "future-manifest"),
            "0.1.0",
            now,
        ),
        "future manifest",
    );
    assert!(
        matches!(problem, UpdateProblem::ManifestNotYetValid { .. }),
        "{problem:?}"
    );

    // Invalid metadata: malformed timestamp and unsupported schema.
    let mut bad_timestamp = good_manifest.clone();
    bad_timestamp.published_at = "2026-13-99 not-a-date".to_string();
    server.set_manifest(authority.envelope(&bad_timestamp));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "bad-timestamp"),
            "0.1.0",
            now,
        ),
        "invalid timestamp",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidManifest),
        "{problem:?}"
    );
    let mut bad_schema = good_manifest.clone();
    bad_schema.schema = 99;
    server.set_manifest(authority.envelope(&bad_schema));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "bad-schema"),
            "0.1.0",
            now,
        ),
        "unsupported schema",
    );
    assert!(
        matches!(problem, UpdateProblem::UnsupportedSchema(99)),
        "{problem:?}"
    );

    // Wrong channel.
    let mut beta = good_manifest.clone();
    beta.channel = Channel::Beta;
    server.set_manifest(authority.envelope(&beta));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "beta"),
            "0.1.0",
            now,
        ),
        "channel mismatch",
    );
    assert!(
        matches!(problem, UpdateProblem::ChannelMismatch { .. }),
        "{problem:?}"
    );

    // Wrong platform and wrong architecture.
    let wrong_platform = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        other_platform(),
        host_arch(),
        now,
        "online-1",
    );
    server.set_manifest(authority.envelope(&wrong_platform));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "wrong-platform"),
            "0.1.0",
            now,
        ),
        "wrong platform",
    );
    assert!(
        matches!(problem, UpdateProblem::NoArtifactForTarget { .. }),
        "{problem:?}"
    );
    let wrong_arch = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        other_arch(),
        now,
        "online-1",
    );
    server.set_manifest(authority.envelope(&wrong_arch));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "wrong-arch"),
            "0.1.0",
            now,
        ),
        "wrong architecture",
    );
    assert!(
        matches!(problem, UpdateProblem::NoArtifactForTarget { .. }),
        "{problem:?}"
    );

    // Up-to-date / downgrade: an older or equal verified release is not offered.
    let mut same_version = good_manifest.clone();
    same_version.version = "0.1.0".to_string();
    server.set_manifest(authority.envelope(&same_version));
    let result = check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "up-to-date"),
        "0.1.0",
        now,
    )
    .expect("a verified non-newer manifest is not an error");
    assert!(
        result.is_none(),
        "a same-version manifest must not be offered"
    );

    // Archive artifacts are refused: the updater never extracts archives.
    let mut archive_suffix = good_manifest.clone();
    archive_suffix.artifacts[0].url = format!("{}/artifact.zip", server.base_url());
    server.set_manifest(authority.envelope(&archive_suffix));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "archive-url"),
            "0.1.0",
            now,
        ),
        "archive url",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidManifest),
        "{problem:?}"
    );
    let mut archive_label = good_manifest.clone();
    archive_label.artifacts[0].archive = "tar.gz".to_string();
    server.set_manifest(authority.envelope(&archive_label));
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), "archive-label"),
            "0.1.0",
            now,
        ),
        "archive label",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidManifest),
        "{problem:?}"
    );

    // Non-HTTPS and credential-bearing artifact URLs are refused.
    for (label, url) in [
        ("plain http", "http://127.0.0.1/artifact".to_string()),
        (
            "embedded credentials",
            "https://user:secret@127.0.0.1/artifact".to_string(),
        ),
    ] {
        let mut insecure = good_manifest.clone();
        insecure.artifacts[0].url = url;
        server.set_manifest(authority.envelope(&insecure));
        let problem = expect_check_problem(
            check_feed(
                &client,
                &server,
                &authority.root,
                &replay_for(workspace.path(), label),
                "0.1.0",
                now,
            ),
            label,
        );
        assert!(
            matches!(problem, UpdateProblem::InsecureUrl),
            "{label}: {problem:?}"
        );
    }

    // Online signing threshold: one signature is insufficient, two distinct
    // online signatures satisfy a threshold of two.
    let (threshold_root_private, threshold_root_public) =
        updater::generate_key_pair().expect("ephemeral root key");
    let (online_one_private, online_one_public) =
        updater::generate_key_pair().expect("ephemeral online key");
    let (online_two_private, online_two_public) =
        updater::generate_key_pair().expect("ephemeral online key");
    let mut threshold_metadata = root_metadata(
        now,
        1,
        vec![
            key_entry("root-threshold", &threshold_root_public, KeyRole::Root, now),
            key_entry(
                "online-threshold-1",
                &online_one_public,
                KeyRole::Online,
                now,
            ),
            key_entry(
                "online-threshold-2",
                &online_two_public,
                KeyRole::Online,
                now,
            ),
        ],
        Vec::new(),
    );
    threshold_metadata.online_threshold = 2;
    let threshold_envelope =
        trust::sign_root_metadata(&threshold_metadata, &[&threshold_root_private])
            .expect("threshold root envelope");
    let threshold_root = trust::bootstrap_trust_root(
        &threshold_envelope,
        &[pinned_fingerprint(&threshold_root_public)],
        now,
    )
    .expect("threshold root bootstraps");
    let threshold_manifest = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "",
    );
    let payload = serde_json::to_vec(&threshold_manifest).expect("manifest JSON");
    let single = updater::sign_envelope_multi(&payload, &[&online_one_private])
        .expect("single signature envelope");
    server.set_manifest(single.clone());
    let problem = expect_check_problem(
        check_feed(
            &client,
            &server,
            &threshold_root,
            &replay_for(workspace.path(), "threshold-one"),
            "0.1.0",
            now,
        ),
        "threshold not met",
    );
    assert!(
        matches!(
            problem,
            UpdateProblem::TrustThresholdNotMet { ref role, required: 2, verified: 1 }
                if role == "online"
        ),
        "{problem:?}"
    );
    let double =
        updater::sign_envelope_multi(&payload, &[&online_one_private, &online_two_private])
            .expect("double signature envelope");
    server.set_manifest(double);
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &threshold_root,
        &replay_for(workspace.path(), "threshold-two"),
        "0.1.0",
        now,
    ));
    assert_eq!(offer.version, "0.2.0");

    assert_untouched("after all rejected manifests");
    assert!(
        server.artifact_requests().is_empty(),
        "no manifest rejection may cause an artifact request"
    );
}

// ---------------------------------------------------------------------------
// Negative artifact and transport scenarios
// ---------------------------------------------------------------------------

#[test]
fn tampered_or_mismatched_artifacts_fail_without_installing() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let genuine = script_for("0.2.0", HealthMode::Ok, 2048);
    let server = TestServer::start(genuine.clone());
    let client = test_client();
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let mut generation = 1u64;

    let assert_clean = |label: &str| {
        assert_eq!(
            fs::read(&target).expect("target readable"),
            old_artifact,
            "{label}"
        );
        assert!(
            !transaction::update_journal_path(&target).exists(),
            "{label}"
        );
        assert_no_transaction_remnants(&target);
    };

    // Modified artifact bytes: same length, different digest.
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), &genuine);
    server.set_manifest(authority.envelope(&manifest));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "tampered-artifact"),
        "0.1.0",
        now,
    ));
    server.set_artifact(genuine.clone());
    server.set_behavior(ArtifactBehavior::TamperByte);
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        generation,
    );
    generation += 1;
    let (problem, resumable) = expect_failed(outcome, "modified artifact");
    assert!(
        matches!(problem, UpdateProblem::DigestMismatch),
        "{problem:?}"
    );
    assert_eq!(resumable, 0);
    assert_clean("modified artifact");

    // Incorrect SHA-256 declared by the manifest while the server serves the
    // genuine artifact bytes (same size, different digest).
    server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
    let mut declared = genuine.clone();
    let midpoint = declared.len() / 2;
    declared[midpoint] ^= 0x21;
    assert_eq!(declared.len(), genuine.len());
    let bad_digest = authority.manifest("0.2.0", &server.artifact_url(), &declared);
    server.set_manifest(authority.envelope(&bad_digest));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "bad-digest"),
        "0.1.0",
        now,
    ));
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        generation,
    );
    generation += 1;
    let (problem, _) = expect_failed(outcome, "incorrect sha256");
    assert!(
        matches!(problem, UpdateProblem::DigestMismatch),
        "{problem:?}"
    );
    assert_clean("incorrect sha256");

    // Incorrect size: server declares a shorter body than the manifest size.
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), &genuine);
    server.set_manifest(authority.envelope(&manifest));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "short-body"),
        "0.1.0",
        now,
    ));
    let short = genuine.len() - 16;
    server.set_behavior(ArtifactBehavior::DeclaredShort(short));
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        generation,
    );
    generation += 1;
    match outcome {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::UnexpectedArtifactLength { declared, expected },
            resumable_bytes,
        } => {
            assert_eq!(declared, short as u64);
            assert_eq!(expected, genuine.len() as u64);
            assert_eq!(resumable_bytes, 0);
        }
        other => panic!("expected a declared length mismatch, got {other:?}"),
    }
    assert_clean("short artifact body");

    // Incorrect size: manifest is smaller than the full body the server sends.
    server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
    let truncated_manifest = authority.manifest("0.2.0", &server.artifact_url(), &genuine[..short]);
    server.set_manifest(authority.envelope(&truncated_manifest));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "long-body"),
        "0.1.0",
        now,
    ));
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        generation,
    );
    generation += 1;
    match outcome {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::UnexpectedArtifactLength { declared, expected },
            resumable_bytes,
        } => {
            assert_eq!(declared, genuine.len() as u64);
            assert_eq!(expected, short as u64);
            assert_eq!(resumable_bytes, 0);
        }
        other => panic!("expected a declared length mismatch, got {other:?}"),
    }
    assert_clean("long artifact body");

    // Missing artifact (404).
    let missing_url = format!("{}/missing", server.base_url());
    let missing = authority.manifest("0.2.0", &missing_url, &genuine);
    server.set_manifest(authority.envelope(&missing));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "missing-artifact"),
        "0.1.0",
        now,
    ));
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        generation,
    );
    match outcome {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::Request { resource, status },
            resumable_bytes,
        } => {
            assert_eq!(resource, crate::app::UpdateResource::Artifact);
            assert_eq!(status, 404);
            assert_eq!(resumable_bytes, 0);
        }
        other => panic!("expected a 404 artifact failure, got {other:?}"),
    }
    assert_clean("missing artifact");

    // HTTP failure on the manifest endpoint.
    server.set_manifest_status(500);
    let result = check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "manifest-500"),
        "0.1.0",
        now,
    );
    match result {
        Err(UpdateFlowError::Request { resource, status }) => {
            assert_eq!(resource, crate::app::UpdateResource::Manifest);
            assert_eq!(status, 500);
        }
        other => panic!("expected a manifest HTTP failure, got {other:?}"),
    }
    assert_clean("manifest 500");
}

#[test]
fn tls_plain_http_and_oversized_manifest_fail_closed() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let genuine = script_for("0.2.0", HealthMode::Ok, 0);
    let server = TestServer::start(genuine.clone());
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), &genuine);
    server.set_manifest(authority.envelope(&manifest));
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let replay = replay_for(workspace.path(), "transport");

    // An untrusted client rejects the loopback certificate: TLS validation is
    // real, not bypassed by the test server.
    let untrusted = untrusted_client();
    match check_feed(&untrusted, &server, &authority.root, &replay, "0.1.0", now) {
        Err(UpdateFlowError::Body(detail)) => assert!(!detail.is_empty()),
        other => panic!("expected a TLS failure while fetching the manifest, got {other:?}"),
    }
    assert!(
        !replay.exists(),
        "a failed TLS check must not write replay state"
    );

    // The same certificate check applies to artifact downloads.
    let trusted = test_client();
    let offer = expect_offer(check_feed(
        &trusted,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    let outcome = download(
        &untrusted,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        1,
    );
    match outcome {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::Body(_),
            resumable_bytes,
        } => assert_eq!(resumable_bytes, 0),
        other => panic!("expected a TLS failure while downloading, got {other:?}"),
    }
    assert_eq!(fs::read(&target).expect("target readable"), old_artifact);
    assert_no_transaction_remnants(&target);

    // Plain HTTP is refused by the HTTPS-only client.
    let http_url = server.manifest_url().replacen("https://", "http://", 1);
    let result = block_on(update_task::check_update_with_trust(
        &trusted,
        TrustCheckContext {
            url: http_url,
            root: &authority.root,
            replay_state_path: &replay,
            current_version: "0.1.0".to_string(),
            channel: Channel::Stable,
            platform: host_platform(),
            arch: host_arch(),
            now_unix: now,
        },
        CancellationToken::new(),
    ));
    assert!(
        matches!(result, Err(UpdateFlowError::Body(_))),
        "plaintext manifest URL must be refused: {result:?}"
    );

    // Oversized manifests are refused from the declared length before their
    // body is buffered.
    let huge =
        TestServer::start_with_manifest(vec![b'x'; updater::MAX_MANIFEST_BYTES + 1], genuine);
    let result = check_feed(
        &trusted,
        &huge,
        &authority.root,
        &replay_for(workspace.path(), "huge"),
        "0.1.0",
        now,
    );
    match result {
        Err(UpdateFlowError::DeclaredTooLarge {
            resource,
            size,
            limit,
        }) => {
            assert_eq!(resource, crate::app::UpdateResource::Manifest);
            assert_eq!(size, (updater::MAX_MANIFEST_BYTES + 1) as u64);
            assert_eq!(limit, updater::MAX_MANIFEST_BYTES as u64);
        }
        other => panic!("expected an oversized manifest rejection, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Interrupted downloads, pause, resume, cancellation
// ---------------------------------------------------------------------------

fn prepare_feed(
    workspace: &Path,
    artifact: &[u8],
    label: &str,
) -> (TestAuthority, TestServer, reqwest::Client, PathBuf) {
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let server = TestServer::start(artifact.to_vec());
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), artifact);
    server.set_manifest(authority.envelope(&manifest));
    let client = test_client();
    let replay = replay_for(workspace, label);
    (authority, server, client, replay)
}

#[test]
fn interrupted_download_resumes_with_range_and_if_range() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 8192);
    let (authority, server, client, replay) = prepare_feed(workspace.path(), &artifact, "resume");
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    let cut = artifact.len() / 2;
    server.set_behavior(ArtifactBehavior::TruncateOnce { cut, served: false });

    let first = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        20,
    );
    let resumable = match first {
        UpdateDownloadOutcome::Failed {
            error: UpdateFlowError::Body(_),
            resumable_bytes,
        } => resumable_bytes,
        other => panic!("expected an interrupted stream failure, got {other:?}"),
    };
    assert!(resumable > 0, "the interrupted prefix must be persisted");
    assert!(
        resumable < artifact.len() as u64,
        "the prefix must be partial"
    );
    assert_eq!(fs::read(&target).expect("target readable"), old_artifact);
    assert!(!transaction::update_journal_path(&target).exists());

    let part = update_task::update_part_path(&target);
    assert_eq!(
        fs::metadata(&part).expect("partial file exists").len(),
        resumable
    );
    let metadata =
        updater::download::load_download_metadata(&part, &offer.version, &offer.artifact)
            .expect("metadata loads")
            .expect("metadata sidecar exists");
    assert_eq!(metadata.version, "0.2.0");
    assert_eq!(metadata.url, offer.artifact.url);
    assert_eq!(metadata.expected_sha256, offer.artifact.sha256);
    assert_eq!(metadata.expected_size, offer.artifact.size);
    assert_eq!(metadata.platform, host_platform());
    assert_eq!(metadata.arch, host_arch());
    assert_eq!(metadata.downloaded, resumable);
    assert_eq!(metadata.etag.as_deref(), Some(TEST_ETAG));
    assert_eq!(metadata.last_modified.as_deref(), Some(TEST_LAST_MODIFIED));
    let prefix = fs::read(&part).expect("partial bytes");
    assert_eq!(metadata.partial_sha256, updater::sha256_hex(&prefix));
    assert_eq!(&prefix[..], &artifact[..resumable as usize]);

    let second = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        21,
    );
    let backup = expect_installed(second, "resumed download");
    assert_eq!(fs::read(&target).expect("installed target"), artifact);
    assert_eq!(fs::read(&backup).expect("backup"), old_artifact);
    assert_no_download_remnants(&target);

    let artifacts = server.artifact_requests();
    assert_eq!(artifacts.len(), 2, "one interrupted request and one resume");
    assert_eq!(artifacts[0].range, None);
    assert_eq!(
        artifacts[1].range.as_deref(),
        Some(format!("bytes={resumable}-").as_str())
    );
    assert_eq!(artifacts[1].if_range.as_deref(), Some(TEST_ETAG));
    let journal = transaction::read_update_journal(&target)
        .expect("journal reads")
        .expect("journal exists");
    assert_eq!(journal.phase, JournalPhase::AwaitingHealth);
    assert_eq!(journal.generation, 21);
}

#[test]
fn resume_falls_back_when_server_ignores_range() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 4096);
    let (authority, server, client, replay) =
        prepare_feed(workspace.path(), &artifact, "always-full");
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    server.set_behavior(ArtifactBehavior::TruncateOnce {
        cut: artifact.len() / 2,
        served: false,
    });
    let first = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        1,
    );
    assert!(
        matches!(first, UpdateDownloadOutcome::Failed { .. }),
        "first attempt is interrupted: {first:?}"
    );

    // Server ignores Range and answers 200 with the full representation; the
    // client discards the partial prefix and streams that response from zero.
    server.set_behavior(ArtifactBehavior::AlwaysFull);
    let second = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        2,
    );
    expect_installed(second, "always-full fallback");
    assert_eq!(fs::read(&target).expect("target"), artifact);
    assert_ne!(fs::read(&target).expect("target"), old_artifact);
    assert_no_download_remnants(&target);

    let artifacts = server.artifact_requests();
    assert_eq!(artifacts.len(), 2);
    assert_eq!(
        artifacts[1].range.as_deref(),
        Some(format!("bytes={}-", artifact.len() / 2).as_str())
    );
    assert_eq!(
        transaction::read_update_journal(&target)
            .expect("journal reads")
            .expect("journal exists")
            .phase,
        JournalPhase::AwaitingHealth
    );
}

#[test]
fn resume_restarts_when_server_rejects_or_misreports_range() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 4096);

    // Case 1: 416 Range Not Satisfiable on resume, then a fresh full GET wins.
    {
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "reject-range");
        let (_dir, target, _old) = install_fixture(workspace.path(), "install-416");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now,
        ));
        server.set_behavior(ArtifactBehavior::TruncateOnce {
            cut: artifact.len() / 2,
            served: false,
        });
        let first = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            1,
        );
        assert!(matches!(first, UpdateDownloadOutcome::Failed { .. }));
        server.set_behavior(ArtifactBehavior::RejectRange);
        let second = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            2,
        );
        expect_installed(second, "416 fallback");
        assert_eq!(fs::read(&target).expect("target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(
            artifacts.len(),
            3,
            "truncated GET, rejected Range GET, fresh GET"
        );
        assert_eq!(artifacts[0].range, None);
        assert_eq!(
            artifacts[1].range.as_deref(),
            Some(format!("bytes={}-", artifact.len() / 2).as_str())
        );
        assert_eq!(artifacts[2].range, None);
    }

    // Case 2: 206 with a Content-Range that does not start at the requested
    // offset; the client restarts with a fresh GET instead of trusting it.
    {
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "bad-content-range");
        let (_dir, target, _old) = install_fixture(workspace.path(), "install-206");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now,
        ));
        server.set_behavior(ArtifactBehavior::TruncateOnce {
            cut: artifact.len() / 2,
            served: false,
        });
        let first = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            1,
        );
        assert!(matches!(first, UpdateDownloadOutcome::Failed { .. }));
        server.set_behavior(ArtifactBehavior::BadContentRange);
        let second = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            2,
        );
        expect_installed(second, "bad content-range fallback");
        assert_eq!(fs::read(&target).expect("target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(artifacts.len(), 3);
        assert!(artifacts[1].range.is_some());
        assert_eq!(artifacts[2].range, None);
    }
}

#[test]
fn resume_handles_changed_validator_and_corrupt_partial() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 4096);

    // The server's validator changes between attempts: If-Range mismatches,
    // the server sends 200 with the full body, and the client restarts fresh.
    {
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "changed-validator");
        let (_dir, target, _old) = install_fixture(workspace.path(), "install-etag");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now,
        ));
        server.set_behavior(ArtifactBehavior::TruncateOnce {
            cut: artifact.len() / 2,
            served: false,
        });
        let first = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            1,
        );
        assert!(matches!(first, UpdateDownloadOutcome::Failed { .. }));
        server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
        server.set_etag(Some("\"v2\""));
        let second = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            2,
        );
        expect_installed(second, "changed validator fallback");
        assert_eq!(fs::read(&target).expect("target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(artifacts[1].if_range.as_deref(), Some(TEST_ETAG));
    }

    // A corrupted partial file is never trusted: its sidecar no longer
    // matches, so the client discards it and starts a fresh GET.
    {
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "corrupt-partial");
        let (_dir, target, _old) = install_fixture(workspace.path(), "install-corrupt");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now,
        ));
        server.set_behavior(ArtifactBehavior::TruncateOnce {
            cut: artifact.len() / 2,
            served: false,
        });
        let first = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            1,
        );
        let resumable = match first {
            UpdateDownloadOutcome::Failed {
                resumable_bytes, ..
            } => resumable_bytes,
            other => panic!("expected an interrupted transfer, got {other:?}"),
        };
        assert!(resumable > 0);
        let part = update_task::update_part_path(&target);
        let mut corrupted = fs::read(&part).expect("partial bytes");
        corrupted[0] ^= 0xff;
        fs::write(&part, corrupted).expect("corrupt partial");
        server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
        let second = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            2,
        );
        expect_installed(second, "corrupt partial fallback");
        assert_eq!(fs::read(&target).expect("target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(
            artifacts[1].range, None,
            "corrupt partial restarts without Range"
        );
    }

    // Without an ETag the server validates with Last-Modified. When that
    // changes between attempts, If-Range no longer matches, the server sends
    // the full 200 representation and the client restarts from byte zero.
    {
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "changed-last-modified");
        server.set_etag(None);
        let (_dir, target, _old) = install_fixture(workspace.path(), "install-last-modified");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now,
        ));
        server.set_behavior(ArtifactBehavior::TruncateOnce {
            cut: artifact.len() / 2,
            served: false,
        });
        let first = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            1,
        );
        assert!(matches!(first, UpdateDownloadOutcome::Failed { .. }));
        server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
        server.set_last_modified(Some("Thu, 02 Jan 2026 00:00:00 GMT"));
        let second = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            2,
        );
        expect_installed(second, "changed last-modified fallback");
        assert_eq!(fs::read(&target).expect("target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(artifacts[1].if_range.as_deref(), Some(TEST_LAST_MODIFIED));
        let metadata = updater::download::load_download_metadata(
            &update_task::update_part_path(&target),
            &offer.version,
            &offer.artifact,
        )
        .expect("metadata probe");
        assert!(
            metadata.is_none(),
            "successful install removes partial metadata"
        );
    }
}

#[test]
fn resume_uses_last_modified_when_no_etag_is_published() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 4096);
    let (authority, server, client, replay) =
        prepare_feed(workspace.path(), &artifact, "last-modified");
    server.set_etag(None);
    let (_dir, target, _old) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    server.set_behavior(ArtifactBehavior::TruncateOnce {
        cut: artifact.len() / 3,
        served: false,
    });
    let first = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        1,
    );
    let resumable = match first {
        UpdateDownloadOutcome::Failed {
            resumable_bytes, ..
        } => resumable_bytes,
        other => panic!("expected an interrupted transfer, got {other:?}"),
    };
    assert!(resumable > 0);
    let part = update_task::update_part_path(&target);
    let metadata =
        updater::download::load_download_metadata(&part, &offer.version, &offer.artifact)
            .expect("metadata loads")
            .expect("metadata exists");
    assert_eq!(metadata.etag, None);
    assert_eq!(metadata.last_modified.as_deref(), Some(TEST_LAST_MODIFIED));

    server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
    let second = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        2,
    );
    expect_installed(second, "last-modified resume");
    assert_eq!(fs::read(&target).expect("target"), artifact);
    assert_no_download_remnants(&target);
    let artifacts = server.artifact_requests();
    assert_eq!(artifacts.len(), 2);
    assert_eq!(
        artifacts[1].range.as_deref(),
        Some(format!("bytes={resumable}-").as_str())
    );
    assert_eq!(artifacts[1].if_range.as_deref(), Some(TEST_LAST_MODIFIED));
}

#[test]
fn pause_persists_metadata_and_resumes_to_installed() {
    block_on(async {
        let workspace = tempfile::tempdir().expect("temp workspace");
        let now = now_unix();
        let artifact = script_for("0.2.0", HealthMode::Ok, 128 * 1024);
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "pause");
        let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
        let offer = expect_offer(
            check_feed_async(&client, &server, &authority.root, &replay, "0.1.0", now).await,
        );
        server.set_behavior(ArtifactBehavior::HonorRange {
            throttle: Some((4096, Duration::from_millis(30))),
        });

        let signals = Signals::new();
        let task = signals.task(&target, &offer.version, &offer.artifact, 11);
        let task_client = client.clone();
        let handle = tokio::spawn(async move {
            update_task::download_and_install_with_client(&task_client, task).await
        });
        let mut requested_pause = false;
        for _ in 0..2000 {
            if signals.progress.load(Ordering::Relaxed) >= 8 * 1024 {
                signals.pause.store(true, Ordering::SeqCst);
                requested_pause = true;
                break;
            }
            if handle.is_finished() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(
            requested_pause,
            "the throttled download made progress before finishing"
        );
        let outcome = handle.await.expect("the download task joins");
        let paused = match outcome {
            UpdateDownloadOutcome::Paused { downloaded } => downloaded,
            other => panic!("expected a paused download, got {other:?}"),
        };
        assert!(
            paused >= 8 * 1024,
            "the pause kept the streamed prefix: {paused}"
        );
        assert!(
            paused < artifact.len() as u64,
            "the pause happened before completion"
        );
        assert_eq!(signals.phase.load(Ordering::Relaxed), UPDATE_PHASE_DOWNLOAD);
        assert_eq!(fs::read(&target).expect("target readable"), old_artifact);
        assert!(!transaction::update_journal_path(&target).exists());

        let part = update_task::update_part_path(&target);
        assert_eq!(fs::metadata(&part).expect("partial exists").len(), paused);
        let metadata =
            updater::download::load_download_metadata(&part, &offer.version, &offer.artifact)
                .expect("metadata loads")
                .expect("pause persisted resumable metadata");
        assert_eq!(metadata.downloaded, paused);
        assert_eq!(metadata.version, "0.2.0");
        assert_eq!(metadata.platform, host_platform());
        assert_eq!(metadata.arch, host_arch());
        assert_eq!(metadata.url, offer.artifact.url);
        assert_eq!(metadata.expected_sha256, offer.artifact.sha256);
        assert_eq!(metadata.expected_size, offer.artifact.size);
        assert_eq!(metadata.etag.as_deref(), Some(TEST_ETAG));
        assert_eq!(metadata.last_modified.as_deref(), Some(TEST_LAST_MODIFIED));
        assert_eq!(
            metadata.partial_sha256,
            updater::sha256_hex(&fs::read(&part).expect("partial bytes"))
        );
        assert!(metadata.updated_at_unix > 0);

        // Resume without throttling so the remainder completes promptly.
        server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
        let resumed = Signals::new();
        let outcome = update_task::download_and_install_with_client(
            &client,
            resumed.task(&target, &offer.version, &offer.artifact, 12),
        )
        .await;
        expect_installed(outcome, "paused then resumed update");
        assert_eq!(fs::read(&target).expect("installed target"), artifact);
        assert_no_download_remnants(&target);
        let artifacts = server.artifact_requests();
        assert_eq!(artifacts.len(), 2);
        assert_eq!(artifacts[0].range, None);
        assert_eq!(
            artifacts[1].range.as_deref(),
            Some(format!("bytes={paused}-").as_str())
        );
        assert_eq!(artifacts[1].if_range.as_deref(), Some(TEST_ETAG));
        let journal = transaction::read_update_journal(&target)
            .expect("journal reads")
            .expect("journal exists");
        assert_eq!(journal.phase, JournalPhase::AwaitingHealth);
        assert_eq!(journal.generation, 12);
        let confirmed = transaction::confirm_transactional(&target, now + 60)
            .expect("confirm")
            .expect("journal exists");
        assert_eq!(confirmed.phase, JournalPhase::Committed);
        assert_no_transaction_remnants(&target);
    });
}

#[test]
fn cancel_removes_partial_state_and_allows_a_clean_restart() {
    block_on(async {
        let workspace = tempfile::tempdir().expect("temp workspace");
        let now = now_unix();
        let artifact = script_for("0.2.0", HealthMode::Ok, 128 * 1024);
        let (authority, server, client, replay) =
            prepare_feed(workspace.path(), &artifact, "cancel");
        let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
        let offer = expect_offer(
            check_feed_async(&client, &server, &authority.root, &replay, "0.1.0", now).await,
        );
        server.set_behavior(ArtifactBehavior::HonorRange {
            throttle: Some((4096, Duration::from_millis(30))),
        });

        let signals = Signals::new();
        let task = signals.task(&target, &offer.version, &offer.artifact, 30);
        let task_client = client.clone();
        let handle = tokio::spawn(async move {
            update_task::download_and_install_with_client(&task_client, task).await
        });
        let mut requested_cancel = false;
        for _ in 0..2000 {
            if signals.progress.load(Ordering::Relaxed) >= 8 * 1024 {
                signals.cancel.cancel();
                requested_cancel = true;
                break;
            }
            if handle.is_finished() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(
            requested_cancel,
            "the throttled download made progress before finishing"
        );
        let outcome = handle.await.expect("the download task joins");
        assert!(
            matches!(outcome, UpdateDownloadOutcome::Cancelled),
            "expected cancellation, got {outcome:?}"
        );
        // Cancellation is idempotent and leaves no partial state behind.
        signals.cancel.cancel();
        assert!(signals.cancel.is_cancelled());
        assert!(!update_task::update_part_path(&target).exists());
        assert!(!updater::download::has_download_metadata(
            &update_task::update_part_path(&target)
        ));
        assert_no_transaction_remnants(&target);
        assert_eq!(fs::read(&target).expect("target readable"), old_artifact);
        assert!(!transaction::update_journal_path(&target).exists());
        assert_eq!(server.artifact_requests().len(), 1);

        // A second attempt with an already-cancelled token returns immediately
        // without touching the network or writing a partial file.
        let outcome = update_task::download_and_install_with_client(
            &client,
            signals.task(&target, &offer.version, &offer.artifact, 31),
        )
        .await;
        assert!(
            matches!(outcome, UpdateDownloadOutcome::Cancelled),
            "pre-cancelled attempt must be cancelled: {outcome:?}"
        );
        assert_eq!(server.artifact_requests().len(), 1);
        assert!(!update_task::update_part_path(&target).exists());

        // Cancelling and restarting later with a fresh generation succeeds.
        server.set_behavior(ArtifactBehavior::HonorRange { throttle: None });
        let restarted = Signals::new();
        let outcome = update_task::download_and_install_with_client(
            &client,
            restarted.task(&target, &offer.version, &offer.artifact, 32),
        )
        .await;
        expect_installed(outcome, "restart after cancellation");
        assert_eq!(fs::read(&target).expect("installed target"), artifact);
        assert_no_download_remnants(&target);
        let journal = transaction::read_update_journal(&target)
            .expect("journal reads")
            .expect("journal exists");
        assert_eq!(journal.phase, JournalPhase::AwaitingHealth);
        assert_eq!(journal.generation, 32);
    });
}

// ---------------------------------------------------------------------------
// Install failure, rollback, recovery and concurrency
// ---------------------------------------------------------------------------

#[test]
fn every_health_check_failure_mode_rolls_back_to_the_previous_executable() {
    let cases = [
        ("wrong-version", HealthMode::WrongVersion),
        ("config-not-loaded", HealthMode::ConfigFalse),
        ("nonzero-exit", HealthMode::ExitFailure),
        ("invalid-json", HealthMode::InvalidJson),
    ];
    for (label, mode) in cases {
        let workspace = tempfile::tempdir().expect("temp workspace");
        let now = now_unix();
        let authority = TestAuthority::new(now);
        let unhealthy = script_for("0.2.0", mode, 0);
        let server = TestServer::start(unhealthy.clone());
        let manifest = authority.manifest("0.2.0", &server.artifact_url(), &unhealthy);
        server.set_manifest(authority.envelope(&manifest));
        let client = test_client();
        let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
        let offer = expect_offer(check_feed(
            &client,
            &server,
            &authority.root,
            &replay_for(workspace.path(), label),
            "0.1.0",
            now,
        ));
        let outcome = download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            900,
        );
        let (problem, resumable) = expect_failed(outcome, label);
        assert!(
            matches!(problem, UpdateProblem::HealthCheckFailed(_)),
            "{label}: {problem:?}"
        );
        assert_eq!(resumable, 0, "{label}");
        assert_eq!(
            fs::read(&target).expect("target"),
            old_artifact,
            "{label}: rollback"
        );
        assert_no_transaction_remnants(&target);
        let journal = transaction::read_update_journal(&target)
            .expect("journal reads")
            .expect("journal exists");
        assert_eq!(journal.phase, JournalPhase::Failed, "{label}");
        assert_eq!(journal.rollback_result.as_deref(), Some("ok"), "{label}");
        assert_eq!(
            journal.error_category.as_deref(),
            Some(error_category::HEALTH_CHECK_FAILED),
            "{label}"
        );
        assert_eq!(journal.failed_version.as_deref(), Some("0.2.0"), "{label}");
        assert_eq!(
            transaction::run_binary_health_check(&target, "0.1.0", Duration::from_secs(10))
                .expect("the previous version is healthy again")
                .version,
            "0.1.0",
            "{label}"
        );
        let diagnostics = transaction::collect_diagnostics(&target)
            .expect("diagnostics collect")
            .expect("diagnostics exist");
        assert_eq!(diagnostics.phase, JournalPhase::Failed, "{label}");
    }
}

#[test]
fn failed_health_check_rolls_back_and_blocks_repeat_installation() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let unhealthy = script_for("0.2.0", HealthMode::WrongVersion, 0);
    let server = TestServer::start(unhealthy.clone());
    let manifest = authority.manifest("0.2.0", &server.artifact_url(), &unhealthy);
    server.set_manifest(authority.envelope(&manifest));
    let client = test_client();
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "health"),
        "0.1.0",
        now,
    ));

    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        40,
    );
    let (problem, resumable) = expect_failed(outcome, "health failure");
    assert!(
        matches!(problem, UpdateProblem::HealthCheckFailed(_)),
        "{problem:?}"
    );
    assert_eq!(resumable, 0);
    assert_eq!(
        fs::read(&target).expect("target"),
        old_artifact,
        "automatic rollback restored the old executable"
    );
    assert_no_transaction_remnants(&target);
    assert_eq!(
        transaction::run_binary_health_check(&target, "0.1.0", Duration::from_secs(10))
            .expect("old installation is healthy again")
            .version,
        "0.1.0"
    );
    let journal = transaction::read_update_journal(&target)
        .expect("journal reads")
        .expect("failed transaction journal exists");
    assert_eq!(journal.phase, JournalPhase::Failed);
    assert_eq!(journal.rollback_result.as_deref(), Some("ok"));
    assert_eq!(
        journal.error_category.as_deref(),
        Some(error_category::HEALTH_CHECK_FAILED)
    );
    assert_eq!(journal.failed_version.as_deref(), Some("0.2.0"));
    assert!(journal.retry_after_unix.is_some());
    assert!(
        journal
            .recovery_action
            .as_deref()
            .is_some_and(|text| text.contains("rolled back"))
    );
    assert!(journal.transitions.iter().any(
        |entry| entry.phase == JournalPhase::RollingBack || entry.phase == JournalPhase::Failed
    ));
    let diagnostics = transaction::collect_diagnostics(&target)
        .expect("diagnostics collect")
        .expect("diagnostics exist");
    let line = diagnostics.to_log_line();
    assert!(
        line.contains("error_category=health_check_failed"),
        "{line}"
    );
    assert!(line.contains("rollback=ok"), "{line}");

    // Repeating the same version inside the retry window is refused before
    // staging, and the old installation stays healthy.
    let artifacts_before = server.artifact_requests().len();
    let retry = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        41,
    );
    let (problem, _) = expect_failed(retry, "retry block");
    match problem {
        UpdateProblem::RetryBlocked {
            version,
            retry_after_unix,
        } => {
            assert_eq!(version, "0.2.0");
            assert!(retry_after_unix > now, "retry window lies in the future");
        }
        other => panic!("expected RetryBlocked, got {other:?}"),
    }
    assert_eq!(fs::read(&target).expect("target"), old_artifact);
    assert_no_transaction_remnants(&target);
    assert_eq!(server.artifact_requests().len(), artifacts_before + 1);
    assert!(
        !updater::rollback_backup_path(&target).exists(),
        "blocked retry creates no backup"
    );
}

#[test]
fn installed_trial_rolls_back_on_unconfirmed_shutdown() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let (authority, server, client, replay) = prepare_feed(workspace.path(), &artifact, "trial");
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    let backup = expect_installed(
        download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            50,
        ),
        "install for trial",
    );
    assert_eq!(fs::read(&target).expect("target"), artifact);

    // Startup after a shutdown before confirmation keeps the healthy trial
    // alive instead of discarding it or rolling back blindly.
    let recovery = transaction::recover_interrupted_update(&target).expect("recovery");
    assert_eq!(recovery, RecoveryOutcome::AwaitingHealth);
    assert_eq!(fs::read(&target).expect("target"), artifact);
    assert_eq!(fs::read(&backup).expect("backup"), old_artifact);

    // The trial does not confirm: roll back to the verified old executable.
    let rolled_back =
        transaction::rollback_transactional(&target, 50, "trial launch did not confirm", now + 30)
            .expect("rollback succeeds");
    assert_eq!(rolled_back.phase, JournalPhase::RolledBack);
    assert_eq!(rolled_back.rollback_result.as_deref(), Some("ok"));
    assert_eq!(
        rolled_back.error_category.as_deref(),
        Some(error_category::ROLLBACK_REQUESTED)
    );
    assert_eq!(fs::read(&target).expect("restored target"), old_artifact);
    assert_no_transaction_remnants(&target);
    assert_eq!(
        transaction::run_binary_health_check(&target, "0.1.0", Duration::from_secs(10))
            .expect("restored old version is healthy")
            .version,
        "0.1.0"
    );
    let transitions = rolled_back.transitions.len();
    let again = transaction::rollback_transactional(&target, 50, "duplicate rollback", now + 31)
        .expect("rollback is idempotent");
    assert_eq!(again.phase, JournalPhase::RolledBack);
    assert_eq!(again.transitions.len(), transitions);
    assert_eq!(fs::read(&target).expect("restored target"), old_artifact);
}

#[test]
fn corrupt_backup_blocks_rollback_and_preserves_evidence() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let (authority, server, client, replay) =
        prepare_feed(workspace.path(), &artifact, "corrupt-backup");
    let (_dir, target, _old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    let backup = expect_installed(
        download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            60,
        ),
        "install for corrupt backup",
    );
    fs::write(&backup, b"corrupted rollback backup bytes").expect("corrupt backup fixture");

    let error = transaction::rollback_transactional(&target, 60, "trial failed", now + 40)
        .expect_err("corrupt backup must block rollback");
    assert!(matches!(error, UpdateError::BackupCorrupt(_)), "{error:?}");
    assert_eq!(
        fs::read(&target).expect("target"),
        artifact,
        "new executable stays in place for inspection"
    );
    assert_eq!(
        fs::read(&backup).expect("backup"),
        b"corrupted rollback backup bytes",
        "corrupt backup is never deleted"
    );
    let journal = transaction::read_update_journal(&target)
        .expect("journal reads")
        .expect("journal exists");
    assert_eq!(journal.phase, JournalPhase::RollingBack);
    assert_eq!(
        journal.error_category.as_deref(),
        Some(error_category::ROLLBACK_FAILED)
    );
    assert!(
        journal
            .rollback_result
            .as_deref()
            .is_some_and(|result| result.starts_with("failed:")),
        "{:?}",
        journal.rollback_result
    );
    assert!(updater::pending_update_path(&target).exists());
}

#[test]
fn concurrent_attempt_and_unrecognised_backup_fail_closed() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let (authority, server, client, replay) = prepare_feed(workspace.path(), &artifact, "lock");
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));

    // Another updater instance holds the exclusive installation lock.
    let lock = transaction::UpdateLock::acquire(&transaction::update_lock_path(&target))
        .expect("the test acquires the update lock");
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        70,
    );
    let (problem, resumable) = expect_failed(outcome, "concurrent attempt");
    assert!(
        matches!(problem, UpdateProblem::UpdateInProgress(_)),
        "{problem:?}"
    );
    assert_eq!(resumable, 0);
    assert_eq!(fs::read(&target).expect("target"), old_artifact);
    assert_no_transaction_remnants(&target);
    assert!(!transaction::update_journal_path(&target).exists());
    drop(lock);
    assert!(!transaction::update_lock_path(&target).exists());

    // An unrecognised file at the backup path blocks installation rather than
    // being overwritten or deleted.
    let backup = updater::rollback_backup_path(&target);
    fs::write(&backup, b"unrecognised backup bytes").expect("stale backup fixture");
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        71,
    );
    let (problem, _) = expect_failed(outcome, "unrecognised backup");
    assert!(
        matches!(problem, UpdateProblem::BackupExists(_)),
        "{problem:?}"
    );
    assert_eq!(fs::read(&target).expect("target"), old_artifact);
    assert_eq!(
        fs::read(&backup).expect("backup"),
        b"unrecognised backup bytes"
    );
    assert!(!updater::pending_update_path(&target).exists());
    assert!(!staged_path(&target).exists());
    assert!(!update_task::update_part_path(&target).exists());
    fs::remove_file(&backup).expect("remove backup fixture");

    // With the lock and backup path clear, the same offer installs cleanly.
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        72,
    );
    let installed_backup = expect_installed(outcome, "install after clearing lock");
    assert_eq!(fs::read(&target).expect("target"), artifact);
    assert_eq!(fs::read(&installed_backup).expect("backup"), old_artifact);
}

#[test]
fn insufficient_disk_space_is_reported_by_the_install_precheck() {
    let directory = tempfile::tempdir().expect("temp directory");
    let error = transaction::check_install_disk_space(directory.path(), u64::MAX)
        .expect_err("no real filesystem has u64::MAX bytes free");
    assert!(
        matches!(error, UpdateError::InsufficientDiskSpace { required, .. } if required == u64::MAX),
        "{error:?}"
    );
    assert_eq!(
        transaction::ensure_disk_space(u64::MAX, 1)
            .unwrap_err()
            .to_string(),
        format!(
            "insufficient disk space: {} bytes required, 1 available",
            u64::MAX
        )
    );
    // The writability probe cleans up after itself.
    let names: Vec<_> = fs::read_dir(directory.path())
        .expect("directory lists")
        .collect();
    assert!(names.is_empty(), "the disk probe leaves no file behind");
}

// ---------------------------------------------------------------------------
// Key-rotation E2E
// ---------------------------------------------------------------------------

#[test]
fn key_rotation_e2e_authorizes_new_keys_and_rejects_unapproved_or_revoked_ones() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let replay = replay_for(workspace.path(), "rotation");
    let (_dir, target, old_artifact) = install_fixture(workspace.path(), "install");

    // Generation 1: root v1 with online key 1.
    let (root1_private, root1_public) = updater::generate_key_pair().expect("root 1");
    let (online1_private, online1_public) = updater::generate_key_pair().expect("online 1");
    let root1_metadata = root_metadata(
        now,
        1,
        vec![
            key_entry("root-1", &root1_public, KeyRole::Root, now),
            key_entry("online-1", &online1_public, KeyRole::Online, now),
        ],
        Vec::new(),
    );
    let root1_envelope =
        trust::sign_root_metadata(&root1_metadata, &[&root1_private]).expect("root v1 envelope");
    let root1 =
        trust::bootstrap_trust_root(&root1_envelope, &[pinned_fingerprint(&root1_public)], now)
            .expect("root v1 bootstraps from its pinned fingerprint");

    let artifact_020 = script_for("0.2.0", HealthMode::Ok, 0);
    let artifact_030 = script_for("0.3.0", HealthMode::Ok, 2048);
    let server = TestServer::start(artifact_020.clone());
    let client = test_client();
    let manifest_020 = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact_020,
        host_platform(),
        host_arch(),
        now,
        "online-1",
    );
    let envelope_020 = sign_manifest(&manifest_020, &online1_private);
    server.set_manifest(envelope_020.clone());

    // Current key works end to end.
    let offer = expect_offer(check_feed(&client, &server, &root1, &replay, "0.1.0", now));
    assert_eq!(offer.version, "0.2.0");
    let backup = expect_installed(
        download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            80,
        ),
        "update with current key",
    );
    assert_eq!(fs::read(&target).expect("target"), artifact_020);
    let backup_bytes = fs::read(&backup).expect("backup");
    assert_eq!(backup_bytes, old_artifact);
    let confirmed = transaction::confirm_transactional(&target, now + 5)
        .expect("confirm")
        .expect("journal exists");
    assert_eq!(confirmed.phase, JournalPhase::Committed);

    // Generation 2: new root and online keys, cross-signed by old and new root.
    let (root2_private, root2_public) = updater::generate_key_pair().expect("root 2");
    let (online2_private, online2_public) = updater::generate_key_pair().expect("online 2");
    let (attacker_private, attacker_public) =
        updater::generate_key_pair().expect("attacker root key");
    let (_attacker_online_private, attacker_online_public) =
        updater::generate_key_pair().expect("attacker online key");
    let rotated_keys = vec![
        key_entry("root-1", &root1_public, KeyRole::Root, now),
        key_entry("root-2", &root2_public, KeyRole::Root, now),
        key_entry("online-1", &online1_public, KeyRole::Online, now),
        key_entry("online-2", &online2_public, KeyRole::Online, now),
    ];
    let rotated_metadata =
        root_metadata(now, 2, rotated_keys.clone(), vec!["online-1".to_string()]);

    // Unapproved root: only the attacker signs a v2 root that replaces the keys.
    let attacker_metadata = root_metadata(
        now,
        2,
        vec![
            key_entry("root-attacker", &attacker_public, KeyRole::Root, now),
            key_entry(
                "online-attacker",
                &attacker_online_public,
                KeyRole::Online,
                now,
            ),
        ],
        Vec::new(),
    );
    let attacker_envelope = trust::sign_root_metadata(&attacker_metadata, &[&attacker_private])
        .expect("attacker root envelope");
    let error = trust::verify_root_transition(&root1, &attacker_envelope, now)
        .expect_err("an unapproved root cannot replace trusted keys");
    assert!(
        matches!(error, UpdateError::TrustThresholdNotMet { ref role, .. } if role == "old-root"),
        "{error:?}"
    );

    // Missing old-root cross-signature: signed only by the new root key.
    let only_new = trust::sign_root_metadata(&rotated_metadata, &[&root2_private])
        .expect("new-root-only envelope");
    let error = trust::verify_root_transition(&root1, &only_new, now)
        .expect_err("a rotation without the old root signature is rejected");
    assert!(
        matches!(error, UpdateError::TrustThresholdNotMet { ref role, .. } if role == "old-root"),
        "{error:?}"
    );

    // Approved rotation is cross-signed by old root 1 and new root 2.
    let rotated_envelope =
        trust::sign_root_metadata(&rotated_metadata, &[&root1_private, &root2_private])
            .expect("cross-signed root v2 envelope");
    server.set_root_document(rotated_envelope.clone());
    let manifest_030 = manifest_for(
        "0.3.0",
        &server.artifact_url(),
        &artifact_030,
        host_platform(),
        host_arch(),
        now,
        "online-2",
    );
    let envelope_030 = sign_manifest(&manifest_030, &online2_private);
    server.set_manifest(envelope_030.clone());

    // Stale client still holding root v1 cannot trust the new online key.
    let problem = expect_check_problem(
        check_feed(&client, &server, &root1, &replay, "0.2.0", now + 1),
        "stale client with new key",
    );
    assert!(
        matches!(problem, UpdateProblem::UnknownKey { ref key_id } if key_id == "online-2"),
        "{problem:?}"
    );

    // Stale client recovers by fetching rotation metadata over the feed and
    // verifying the cross-signed transition from its pinned root.
    let root_response = block_on(async {
        client
            .get(server.root_url())
            .send()
            .await
            .expect("root metadata request")
            .error_for_status()
            .expect("root metadata status")
            .bytes()
            .await
            .expect("root metadata bytes")
    });
    let rotated = trust::verify_root_transition(&root1, &root_response, now + 1)
        .expect("cross-signed rotation is accepted");
    assert_eq!(rotated.metadata.root_version, 2);
    assert_eq!(
        rotated.signing_key_ids,
        vec!["root-1".to_string(), "root-2".to_string()]
    );
    assert!(
        rotated
            .metadata
            .revoked_key_ids
            .contains(&"online-1".to_string())
    );

    // Old manifest signed by the now-revoked key is rejected under root v2.
    server.set_manifest(envelope_020.clone());
    let problem = expect_check_problem(
        check_feed(&client, &server, &rotated, &replay, "0.2.0", now + 2),
        "old manifest under rotated root",
    );
    assert!(
        matches!(problem, UpdateProblem::KeyRevoked { ref key_id } if key_id == "online-1"),
        "{problem:?}"
    );

    // A fresh manifest signed by the revoked online key is also rejected.
    let revoked_fresh = manifest_for(
        "0.3.0",
        &server.artifact_url(),
        &artifact_030,
        host_platform(),
        host_arch(),
        now,
        "online-1",
    );
    server.set_manifest(sign_manifest(&revoked_fresh, &online1_private));
    let problem = expect_check_problem(
        check_feed(&client, &server, &rotated, &replay, "0.2.0", now + 3),
        "revoked key fresh manifest",
    );
    assert!(
        matches!(problem, UpdateProblem::KeyRevoked { ref key_id } if key_id == "online-1"),
        "{problem:?}"
    );

    // The new online key becomes usable only through the verified rotation.
    server.set_manifest(envelope_030.clone());
    server.set_artifact(artifact_030.clone());
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &rotated,
        &replay,
        "0.2.0",
        now + 4,
    ));
    assert_eq!(offer.version, "0.3.0");
    let backup = expect_installed(
        download(
            &client,
            &Signals::new(),
            &target,
            &offer.version,
            &offer.artifact,
            81,
        ),
        "update with rotated key",
    );
    assert_eq!(fs::read(&target).expect("target"), artifact_030);
    assert_eq!(fs::read(&backup).expect("backup"), artifact_020);
    assert_eq!(
        transaction::run_binary_health_check(&target, "0.3.0", Duration::from_secs(10))
            .expect("updated binary is healthy")
            .version,
        "0.3.0"
    );
    let confirmed = transaction::confirm_transactional(&target, now + 10)
        .expect("confirm")
        .expect("journal exists");
    assert_eq!(confirmed.phase, JournalPhase::Committed);
    assert_eq!(
        trust::load_replay_state(&replay)
            .expect("replay state loads")
            .expect("replay state exists")
            .version,
        "0.3.0"
    );
    assert_eq!(
        root_response.as_ref(),
        server.lock_state().root_document.as_slice(),
        "the transition was verified from the bytes served by the feed"
    );
    assert!(rotated_envelope.len() > 64);
}

// ---------------------------------------------------------------------------
// Replay protection, traversal hygiene and archive surface
// ---------------------------------------------------------------------------

#[test]
fn replay_and_conflicting_manifests_are_rejected_across_clients() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let server = TestServer::start(artifact.clone());
    let client = test_client();
    let replay = replay_for(workspace.path(), "replay");

    let newer = manifest_for(
        "0.3.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "online-1",
    );
    server.set_manifest(authority.envelope(&newer));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now,
    ));
    assert_eq!(offer.version, "0.3.0");

    // Replaying an older validly signed release after accepting 0.3.0.
    let older = manifest_for(
        "0.2.0",
        &server.artifact_url(),
        &artifact,
        host_platform(),
        host_arch(),
        now,
        "online-1",
    );
    server.set_manifest(authority.envelope(&older));
    let problem = expect_check_problem(
        check_feed(&client, &server, &authority.root, &replay, "0.1.0", now + 1),
        "downgrade replay",
    );
    assert!(
        matches!(problem, UpdateProblem::ReplayDetected(_)),
        "{problem:?}"
    );

    // A different signed payload for the same version is a conflicting replay.
    let mut conflicting = newer.clone();
    conflicting.notes = "conflicting release notes for the same version".to_string();
    server.set_manifest(authority.envelope(&conflicting));
    let problem = expect_check_problem(
        check_feed(&client, &server, &authority.root, &replay, "0.1.0", now + 2),
        "same-version conflicting replay",
    );
    assert!(
        matches!(problem, UpdateProblem::ReplayDetected(_)),
        "{problem:?}"
    );

    // The identical accepted manifest is idempotently accepted on re-check.
    server.set_manifest(authority.envelope(&newer));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay,
        "0.1.0",
        now + 3,
    ));
    assert_eq!(offer.version, "0.3.0");

    // Replay state survives a new client instance (persisted to disk).
    let persisted = trust::load_replay_state(&replay)
        .expect("state loads")
        .expect("state exists");
    assert_eq!(persisted.version, "0.3.0");
    let fresh_client = test_client();
    server.set_manifest(authority.envelope(&older));
    let problem = expect_check_problem(
        check_feed(
            &fresh_client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now + 4,
        ),
        "replay across client instance",
    );
    assert!(
        matches!(problem, UpdateProblem::ReplayDetected(_)),
        "{problem:?}"
    );

    // A corrupt replay-state file fails closed instead of being forgotten.
    fs::write(&replay, b"{not valid json").expect("corrupt replay state");
    server.set_manifest(authority.envelope(&newer));
    let problem = expect_check_problem(
        check_feed(
            &fresh_client,
            &server,
            &authority.root,
            &replay,
            "0.1.0",
            now + 5,
        ),
        "corrupt replay state",
    );
    assert!(
        matches!(problem, UpdateProblem::InvalidReplayState(_)),
        "{problem:?}"
    );
}

#[test]
fn unsafe_names_and_archive_vectors_stay_out_of_the_install_directory() {
    let workspace = tempfile::tempdir().expect("temp workspace");
    let now = now_unix();
    let authority = TestAuthority::new(now);
    let artifact = script_for("0.2.0", HealthMode::Ok, 0);
    let server = TestServer::start(artifact.clone());
    let client = test_client();

    // Local staging refuses traversal names outright.
    assert!(!updater::is_safe_file_name("../escape"));
    assert!(!updater::is_safe_file_name("nested/name"));
    let staging = tempfile::tempdir().expect("staging dir");
    let error = updater::stage_artifact(
        staging.path(),
        "../escape",
        &artifact_entry(&artifact, &server),
        &artifact,
    )
    .expect_err("traversal file name is refused");
    assert!(matches!(error, UpdateError::UnsafeFileName(_)), "{error:?}");

    // A manifest URL with parent segments is still fetched over HTTPS, but the
    // local partial, staging, backup and journal paths are fixed siblings of
    // the target: nothing is written outside the installation directory.
    let parent_dir = workspace.path().join("parent");
    let install_dir = parent_dir.join("install");
    fs::create_dir_all(&install_dir).expect("install dir");
    let target = install_dir.join(target_file_name());
    let old_artifact = script_for("0.1.0", HealthMode::Ok, 0);
    write_target(&target, &old_artifact);
    let traversal_url = format!("{}/nested/../artifact", server.base_url());
    let manifest = authority.manifest("0.2.0", &traversal_url, &artifact);
    server.set_manifest(authority.envelope(&manifest));
    let offer = expect_offer(check_feed(
        &client,
        &server,
        &authority.root,
        &replay_for(workspace.path(), "traversal"),
        "0.1.0",
        now,
    ));
    let outcome = download(
        &client,
        &Signals::new(),
        &target,
        &offer.version,
        &offer.artifact,
        90,
    );
    expect_installed(outcome, "traversal URL update");
    assert_eq!(fs::read(&target).expect("target"), artifact);
    assert_no_download_remnants(&target);
    let mut parent_entries: Vec<String> = fs::read_dir(&parent_dir)
        .expect("parent lists")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    parent_entries.sort();
    assert_eq!(
        parent_entries,
        vec!["install".to_string()],
        "nothing escaped the install directory"
    );
    assert!(!workspace.path().join("artifact").exists());
    assert!(!workspace.path().join("escape").exists());
    // Only the installed target and its journal live in the install directory.
    let mut install_entries: Vec<String> = fs::read_dir(&install_dir)
        .expect("install lists")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    install_entries.sort();
    let mut expected = vec![
        target_file_name().to_string(),
        format!("{}.update-journal.json", target_file_name()),
        format!("{}.previous", target_file_name()),
        format!("{}.pending-update", target_file_name()),
    ];
    expected.sort();
    assert_eq!(install_entries, expected);
}

fn artifact_entry(artifact: &[u8], server: &TestServer) -> Artifact {
    artifact_entry_for(artifact, &server.artifact_url())
}

fn artifact_entry_for(artifact: &[u8], url: &str) -> Artifact {
    Artifact {
        platform: host_platform(),
        arch: host_arch(),
        url: url.to_string(),
        sha256: updater::sha256_hex(artifact),
        size: artifact.len() as u64,
        archive: String::new(),
    }
}
