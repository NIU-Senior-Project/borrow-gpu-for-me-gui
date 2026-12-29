use std::{
    fmt,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::de::DeserializeOwned;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::{
    config::ClientConfig,
    model::{Artifact, BillingRecord, JobRecord, JobSpec, LogChunk, NodeRecord, UsageRecord},
};

const MAX_JSON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ERROR_BYTES: u64 = 64 * 1024;

fn without_secret(message: impl AsRef<str>, secret: &str) -> String {
    let message = message.as_ref();
    if secret.is_empty() {
        message.to_string()
    } else {
        message.replace(secret, "<redacted>")
    }
}

#[derive(Debug)]
pub enum ClientError {
    Network(String),
    Http {
        status: u16,
        code: String,
        message: String,
    },
    InvalidResponse(String),
    Validation(String),
    Io(String),
    Integrity(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(message) => write!(formatter, "Cannot reach Manager: {message}"),
            Self::Http {
                status,
                code,
                message,
            } if !code.is_empty() => {
                write!(formatter, "HTTP {status} · {code}: {message}")
            }
            Self::Http { status, message, .. } => write!(formatter, "HTTP {status}: {message}"),
            Self::InvalidResponse(message) => write!(formatter, "Invalid Manager response: {message}"),
            Self::Validation(message) | Self::Io(message) | Self::Integrity(message) => {
                formatter.write_str(message)
            }
        }
    }
}

impl ClientError {
    fn redacted(self, secret: &str) -> Self {
        match self {
            Self::Network(message) => Self::Network(without_secret(message, secret)),
            Self::Http {
                status,
                code,
                message,
            } => Self::Http {
                status,
                code: without_secret(code, secret),
                message: without_secret(message, secret),
            },
            Self::InvalidResponse(message) => Self::InvalidResponse(without_secret(message, secret)),
            Self::Validation(message) => Self::Validation(without_secret(message, secret)),
            Self::Io(message) => Self::Io(without_secret(message, secret)),
            Self::Integrity(message) => Self::Integrity(without_secret(message, secret)),
        }
    }
}

impl std::error::Error for ClientError {}

/// Blocking transport intended for GPUI background tasks. Every instance uses
/// one explicit request per method; no operation is retried automatically.
#[derive(Clone)]
pub struct ManagerClient {
    base_url: Url,
    token: String,
    agent: ureq::Agent,
}

impl ManagerClient {
    pub fn new(config: &ClientConfig) -> Result<Self, ClientError> {
        config.validate().map_err(ClientError::Validation)?;
        if config.token.is_empty() {
            return Err(ClientError::Validation(
                "No saved user token; sign in to the Manager first".into(),
            ));
        }
        let mut base_url = Url::parse(&config.manager_url)
            .map_err(|error| ClientError::Validation(format!("Invalid Manager URL: {error}")))?;
        if !matches!(base_url.scheme(), "http" | "https") {
            return Err(ClientError::Validation(
                "Manager URL must use HTTP or HTTPS".into(),
            ));
        }
        if !base_url.username().is_empty() || base_url.password().is_some() {
            return Err(ClientError::Validation(
                "Manager URL must not contain credentials; use the token field".into(),
            ));
        }
        if !matches!(base_url.path(), "" | "/") || base_url.query().is_some() || base_url.fragment().is_some()
        {
            return Err(ClientError::Validation(
                "Manager URL must be an origin without a path, query, or fragment".into(),
            ));
        }
        base_url.set_path("");
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent(concat!("bgfm-desktop/", env!("CARGO_PKG_VERSION")))
            .timeout_global(None)
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_recv_response(Some(Duration::from_secs(12)))
            .timeout_recv_body(Some(Duration::from_secs(60)))
            .build()
            .new_agent();
        Ok(Self {
            base_url,
            token: config.token.clone(),
            agent,
        })
    }

    pub fn health(&self) -> Result<Value, ClientError> {
        self.json("GET", &["healthz"], None, None)
    }

    pub fn snapshot(&self) -> Result<(Vec<NodeRecord>, Vec<JobRecord>), ClientError> {
        #[derive(serde::Deserialize)]
        struct Nodes {
            nodes: Vec<NodeRecord>,
        }
        #[derive(serde::Deserialize)]
        struct Jobs {
            jobs: Vec<JobRecord>,
        }
        let nodes: Nodes = self.json("GET", &["v1", "nodes"], None, None)?;
        let jobs: Jobs = self.json("GET", &["v1", "jobs"], None, None)?;
        Ok((nodes.nodes, jobs.jobs))
    }

    pub fn submit(&self, spec: &JobSpec, idempotency_key: &str) -> Result<JobRecord, ClientError> {
        spec.validate().map_err(ClientError::Validation)?;
        if !valid_idempotency_key(idempotency_key) {
            return Err(ClientError::Validation(
                "Invalid generated idempotency key".into(),
            ));
        }
        let body = serde_json::to_vec(spec)
            .map_err(|error| ClientError::Validation(format!("Cannot encode job: {error}")))?;
        self.json_inner("POST", &["v1", "jobs"], Some(body), None, Some(idempotency_key))
    }

    pub fn create_dev_shell(&self, spec: &JobSpec, idempotency_key: &str) -> Result<JobRecord, ClientError> {
        spec.validate().map_err(ClientError::Validation)?;
        if !valid_idempotency_key(idempotency_key) {
            return Err(ClientError::Validation(
                "Invalid generated idempotency key".into(),
            ));
        }
        let body = serde_json::to_vec(spec)
            .map_err(|error| ClientError::Validation(format!("Cannot encode dev shell: {error}")))?;
        self.json_inner(
            "POST",
            &["v1", "dev-shells"],
            Some(body),
            None,
            Some(idempotency_key),
        )
    }

    pub fn update_dev_lease(&self, job_id: &str, seconds: u64) -> Result<JobRecord, ClientError> {
        if !(1..=86_400).contains(&seconds) {
            return Err(ClientError::Validation(
                "Lease seconds must be between 1 and 86400".into(),
            ));
        }
        let body = serde_json::to_vec(&serde_json::json!({"seconds": seconds}))
            .map_err(|error| ClientError::Validation(format!("Cannot encode lease: {error}")))?;
        self.json(
            "PATCH",
            &["v1", "jobs", job_id, "dev-shell", "lease"],
            Some(body),
            None,
        )
    }

    pub fn billing(&self, job_id: &str) -> Result<BillingRecord, ClientError> {
        self.json("GET", &["v1", "jobs", job_id, "billing"], None, None)
    }

    pub fn cancel(&self, job_id: &str) -> Result<JobRecord, ClientError> {
        self.json(
            "POST",
            &["v1", "jobs", job_id, "cancel"],
            Some(b"{}".to_vec()),
            None,
        )
    }

    pub fn logs(&self, job_id: &str, cursor: u64) -> Result<LogChunk, ClientError> {
        let query = format!("cursor={cursor}&max_bytes=65536");
        self.json("GET", &["v1", "jobs", job_id, "logs"], None, Some(&query))
    }

    pub fn artifacts(&self, job_id: &str) -> Result<Vec<Artifact>, ClientError> {
        #[derive(serde::Deserialize)]
        struct Artifacts {
            artifacts: Vec<Artifact>,
        }
        let result: Artifacts = self.json("GET", &["v1", "jobs", job_id, "artifacts"], None, None)?;
        Ok(result.artifacts)
    }

    pub fn usage(&self, job_id: &str) -> Result<UsageRecord, ClientError> {
        self.json("GET", &["v1", "usage", job_id], None, None)
    }

    /// Download to a sibling temporary file, verify content, then atomically
    /// expose it at `destination`. Existing destinations are never modified on
    /// network failure, truncation, or SHA-256 mismatch.
    pub fn download_artifact(
        &self,
        job_id: &str,
        artifact: &Artifact,
        destination: &Path,
    ) -> Result<DownloadReceipt, ClientError> {
        validate_artifact(artifact)?;
        if artifact.name.is_empty()
            || artifact.name.contains(['/', '\\'])
            || artifact.name == "."
            || artifact.name == ".."
        {
            return Err(ClientError::Validation("Unsafe artifact file name".into()));
        }
        if destination.as_os_str().is_empty() {
            return Err(ClientError::Validation("Choose an artifact destination".into()));
        }
        let parent = destination
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)
            .map_err(|error| ClientError::Io(format!("Cannot create download folder: {error}")))?;
        let temporary = parent.join(format!(".{}.{}.download", artifact.name, Uuid::new_v4()));
        let result = self.download_to_temporary(job_id, artifact, &temporary);
        match result {
            Ok(receipt) => {
                if let Err(error) = fs::rename(&temporary, destination) {
                    let _ = fs::remove_file(&temporary);
                    return Err(ClientError::Io(format!("Cannot finalize artifact: {error}")));
                }
                Ok(DownloadReceipt {
                    path: destination.to_path_buf(),
                    ..receipt
                })
            }
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                Err(error)
            }
        }
    }

    fn download_to_temporary(
        &self,
        job_id: &str,
        artifact: &Artifact,
        temporary: &Path,
    ) -> Result<DownloadReceipt, ClientError> {
        let mut response = self.request(
            "GET",
            &["v1", "jobs", job_id, "artifacts", &artifact.name],
            None,
            None,
        )?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(read_http_error(response).redacted(&self.token));
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut output = options
            .open(temporary)
            .map_err(|error| ClientError::Io(format!("Cannot create private download: {error}")))?;
        let mut reader = response.body_mut().as_reader();
        let mut hash = Sha256::new();
        let mut received = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];
        loop {
            let count = reader
                .read(&mut buffer)
                .map_err(|error| ClientError::Network(format!("Artifact transfer failed: {error}")))?;
            if count == 0 {
                break;
            }
            received = received
                .checked_add(count as u64)
                .ok_or_else(|| ClientError::Integrity("Artifact size overflow".into()))?;
            if received > artifact.size {
                return Err(ClientError::Integrity(
                    "Artifact exceeds its recorded size".into(),
                ));
            }
            hash.update(&buffer[..count]);
            output
                .write_all(&buffer[..count])
                .map_err(|error| ClientError::Io(format!("Cannot save artifact: {error}")))?;
        }
        output
            .flush()
            .and_then(|()| output.sync_all())
            .map_err(|error| ClientError::Io(format!("Cannot sync artifact: {error}")))?;
        let sha256 = hex::encode(hash.finalize());
        if received != artifact.size || sha256 != artifact.sha256.to_ascii_lowercase() {
            return Err(ClientError::Integrity(
                "Artifact failed size or SHA-256 verification; it was not saved".into(),
            ));
        }
        Ok(DownloadReceipt {
            path: temporary.to_path_buf(),
            size: received,
            sha256,
        })
    }

    fn json<T: DeserializeOwned>(
        &self,
        method: &str,
        parts: &[&str],
        body: Option<Vec<u8>>,
        query: Option<&str>,
    ) -> Result<T, ClientError> {
        self.json_inner(method, parts, body, query, None)
    }

    fn json_inner<T: DeserializeOwned>(
        &self,
        method: &str,
        parts: &[&str],
        body: Option<Vec<u8>>,
        query: Option<&str>,
        idempotency_key: Option<&str>,
    ) -> Result<T, ClientError> {
        let mut response = self.request_with_key(method, parts, body, query, idempotency_key)?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(read_http_error(response).redacted(&self.token));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_JSON_BYTES)
            .read_to_vec()
            .map_err(|error| ClientError::Network(format!("Could not read response: {error}")))?;
        serde_json::from_slice(&bytes).map_err(|error| ClientError::InvalidResponse(error.to_string()))
    }

    fn request(
        &self,
        method: &str,
        parts: &[&str],
        body: Option<Vec<u8>>,
        query: Option<&str>,
    ) -> Result<ureq::http::Response<ureq::Body>, ClientError> {
        self.request_with_key(method, parts, body, query, None)
    }

    fn request_with_key(
        &self,
        method: &str,
        parts: &[&str],
        body: Option<Vec<u8>>,
        query: Option<&str>,
        idempotency_key: Option<&str>,
    ) -> Result<ureq::http::Response<ureq::Body>, ClientError> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|_| ClientError::Validation("Manager URL cannot contain API paths".into()))?
            .extend(parts);
        url.set_query(query);
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(url.as_str())
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {}", self.token));
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        if body.is_some() {
            request = request.header("Content-Type", "application/json");
        }
        let request = request
            .body(body.unwrap_or_default())
            .map_err(|error| ClientError::Validation(error.to_string()))?;
        self.agent
            .run(request)
            .map_err(|error| ClientError::Network(without_secret(error.to_string(), &self.token)))
    }
}

#[derive(Debug, Clone)]
pub struct DownloadReceipt {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

fn valid_idempotency_key(key: &str) -> bool {
    (8..=128).contains(&key.len())
        && key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

fn validate_artifact(artifact: &Artifact) -> Result<(), ClientError> {
    if artifact.sha256.len() != 64 || !artifact.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ClientError::Validation(
            "Artifact has an invalid SHA-256 metadata value".into(),
        ));
    }
    Ok(())
}

fn read_http_error(mut response: ureq::http::Response<ureq::Body>) -> ClientError {
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ERROR_BYTES)
        .read_to_vec();
    let parsed = bytes
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    let error = parsed.as_ref().and_then(|value| value.get("error"));
    let code = error
        .and_then(|value| value.get("code"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let message = error
        .and_then(|value| value.get("message"))
        .and_then(Value::as_str)
        .unwrap_or("The Manager rejected the request")
        .to_string();
    ClientError::Http {
        status,
        code,
        message,
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    fn fixture(
        response: impl Into<String>,
    ) -> (ManagerClient, mpsc::Receiver<String>, thread::JoinHandle<()>) {
        let response = response.into();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (headers_tx, headers_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                request.push_str(&line);
            }
            headers_tx.send(request).unwrap();
            stream.write_all(response.as_bytes()).unwrap();
        });
        let client = ManagerClient::new(&ClientConfig {
            version: 1,
            manager_url: format!("http://{address}"),
            token: "test-user-token".into(),
        })
        .unwrap();
        (client, headers_rx, worker)
    }

    #[test]
    fn health_sends_the_expected_authenticated_request() {
        let (client, headers, worker) = fixture(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}",
        );
        assert_eq!(client.health().unwrap()["status"], "ok");
        let request = headers.recv().unwrap();
        assert!(request.starts_with("GET /healthz HTTP/1.1\r\n"));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer test-user-token\r\n")
        );
        worker.join().unwrap();
    }

    #[test]
    fn structured_error_is_sanitized() {
        let (client, _headers, worker) = fixture(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: 71\r\nConnection: close\r\n\r\n{\"error\":{\"code\":\"UNAUTHORIZED\",\"message\":\"bad token test-user-token\"}}",
        );
        let message = client.health().unwrap_err().to_string();
        assert!(message.contains("UNAUTHORIZED"));
        assert!(message.contains("<redacted>"));
        assert!(!message.contains("test-user-token"));
        worker.join().unwrap();
    }

    #[test]
    fn dropped_submit_is_not_retried_and_keeps_its_explicit_key() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let worker = thread::spawn(move || {
            let started = Instant::now();
            let mut first_request_at = None;
            let mut requests = Vec::new();
            loop {
                let now = Instant::now();
                if first_request_at
                    .is_some_and(|first| now.duration_since(first) >= Duration::from_millis(250))
                {
                    break;
                }
                assert!(
                    first_request_at.is_some() || now.duration_since(started) < Duration::from_secs(10),
                    "client did not make its first request"
                );
                match listener.accept() {
                    Ok((stream, _)) => {
                        first_request_at.get_or_insert_with(Instant::now);
                        let mut reader = BufReader::new(stream);
                        let mut request = String::new();
                        loop {
                            let mut line = String::new();
                            reader.read_line(&mut line).unwrap();
                            if line == "\r\n" || line.is_empty() {
                                break;
                            }
                            request.push_str(&line);
                        }
                        requests.push(request);
                        // Deliberately disconnect without a status line. This
                        // makes acceptance unknown to the client.
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("local test listener failed: {error}"),
                }
            }
            requests
        });
        let client = ManagerClient::new(&ClientConfig {
            version: 1,
            manager_url: format!("http://{address}"),
            token: "test-user-token".into(),
        })
        .unwrap();
        let spec = JobSpec {
            image: "docker.io/library/alpine:3.22".into(),
            script: "echo one-explicit-request".into(),
            gpu_count: 1,
            max_runtime_seconds: 60,
            max_price_micros_per_hour: 0,
            queue_timeout_seconds: 60,
            ..JobSpec::default()
        };
        let error = client
            .submit(&spec, "gui-stable-idempotency-key")
            .expect_err("disconnecting without a response must be visible");
        let diagnostic = error.to_string();
        assert!(!diagnostic.contains("test-user-token"));
        let requests = worker.join().unwrap();
        assert_eq!(requests.len(), 1, "an unknown POST outcome is never retried");
        assert!(requests[0].starts_with("POST /v1/jobs HTTP/1.1\r\n"));
        assert!(
            requests[0]
                .to_ascii_lowercase()
                .contains("idempotency-key: gui-stable-idempotency-key\r\n")
        );
    }

    #[test]
    fn dev_lease_and_billing_use_the_versioned_job_routes() {
        let job_id = "job_0123456789abcdef0123456789abcdef";
        let billing = BillingRecord {
            job_id: job_id.into(),
            status: crate::model::JobStatus::Running,
            record_type: "live_estimate".into(),
            currency: "USD".into(),
            started_at_ms: 10_000,
            billed_through_ms: 10_001,
            billable_runtime_ms: 1,
            unit_price_micros_per_hour: 1,
            estimated_cost_micros: 1,
            rounding: "ceil".into(),
            milliseconds_per_hour: 3_600_000,
            ..Default::default()
        };
        let body = serde_json::to_vec(&billing).unwrap();
        let (client, headers, worker) = fixture(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            String::from_utf8(body).unwrap()
        ));
        assert_eq!(client.billing(job_id).unwrap().estimated_cost_micros, 1);
        assert!(
            headers
                .recv()
                .unwrap()
                .starts_with(&format!("GET /v1/jobs/{job_id}/billing HTTP/1.1\r\n"))
        );
        worker.join().unwrap();

        let body =
            br#"{"job_id":"job_0123456789abcdef0123456789abcdef","status":"RUNNING","dev_shell":true}"#;
        let (client, headers, worker) = fixture(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            String::from_utf8(body.to_vec()).unwrap()
        ));
        assert!(client.update_dev_lease(job_id, 90).unwrap().dev_shell);
        assert!(
            headers
                .recv()
                .unwrap()
                .starts_with(&format!("PATCH /v1/jobs/{job_id}/dev-shell/lease HTTP/1.1\r\n"))
        );
        worker.join().unwrap();
        assert!(client.update_dev_lease(job_id, 0).is_err());
        assert!(client.update_dev_lease(job_id, 86_401).is_err());
    }

    #[test]
    fn download_verifies_hash_and_never_publishes_bad_content() {
        // A mismatched body must leave both the destination and the
        // original directory contents untouched.
        let directory = tempfile::tempdir().unwrap();
        let artifact = Artifact {
            name: "result.txt".into(),
            size: 3,
            sha256: hex::encode(Sha256::digest(b"bad")),
        };
        let (client, _headers, worker) =
            fixture("HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nabc");
        let destination = directory.path().join("result.txt");
        fs::write(&destination, b"original").unwrap();
        let result = client.download_artifact("job_test", &artifact, &destination);
        assert!(result.is_err(), "{result:?}");
        assert_eq!(fs::read(&destination).unwrap(), b"original");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        worker.join().unwrap();
    }

    #[test]
    fn invalid_manager_origins_and_artifacts_fail_offline() {
        for url in [
            "ftp://manager.test",
            "https://user:password@manager.test",
            "http://manager.test/api",
        ] {
            assert!(
                ManagerClient::new(&ClientConfig {
                    version: 1,
                    manager_url: url.into(),
                    token: "token".into()
                })
                .is_err()
            );
        }
        let client = ManagerClient::new(&ClientConfig {
            version: 1,
            manager_url: "http://127.0.0.1:1".into(),
            token: "token".into(),
        })
        .unwrap();
        let bad = Artifact {
            name: "../escape".into(),
            size: 0,
            sha256: "0".repeat(64),
        };
        assert!(
            client
                .download_artifact("job_test", &bad, Path::new("unused"))
                .is_err()
        );
    }
}
