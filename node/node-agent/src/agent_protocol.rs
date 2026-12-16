use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use openssl::{pkey::PKey, x509::X509};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::inventory::HostInventory;

#[derive(Debug, thiserror::Error)]
pub enum AgentProtocolError {
    #[error("invalid HTTPS endpoint")]
    InvalidEndpoint,
    #[error("could not read enrollment token from standard input")]
    TokenInput,
    #[error("enrollment token must be a 64-character hexadecimal value")]
    InvalidToken,
    #[error("identity material is missing or invalid: {0}")]
    InvalidIdentity(&'static str),
    #[error("HTTPS request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("server rejected the request with HTTP {0}")]
    HttpStatus(reqwest::StatusCode),
    #[error("could not access identity files: {0}")]
    Io(#[from] io::Error),
    #[error("certificate processing failed")]
    Certificate,
    #[error("JSON processing failed: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Deserialize)]
struct EnrollmentResponse {
    node_id: Uuid,
    certificate_pem: String,
    fingerprint_sha256: String,
    serial_number: String,
    not_after: String,
}

#[derive(Debug, Serialize)]
struct HeartbeatRequest {
    message_id: Uuid,
    agent_version: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct HeartbeatResponse {
    pub(crate) accepted: bool,
    pub(crate) received_at: String,
}

#[derive(Debug, Serialize)]
struct InventoryRequest {
    message_id: Uuid,
    inventory: Value,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct InventoryResponse {
    pub(crate) accepted: bool,
    pub(crate) received_at: String,
    pub(crate) bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct EnrollmentSummary {
    pub node_id: Uuid,
    pub certificate_path: PathBuf,
    pub fingerprint_sha256: String,
    pub serial_number: String,
    pub not_after: String,
}

fn validate_https_endpoint(value: &str) -> Result<(), AgentProtocolError> {
    let parsed = reqwest::Url::parse(value).map_err(|_| AgentProtocolError::InvalidEndpoint)?;
    if parsed.scheme() != "https"
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AgentProtocolError::InvalidEndpoint);
    }
    Ok(())
}

fn api_url(base: &str, path: &str) -> String {
    format!("{}{}", base.trim_end_matches('/'), path)
}

/// Reads the one-time enrollment token from stdin so it is not placed in shell
/// history or exposed in the process argument list.
fn read_enrollment_token() -> Result<String, AgentProtocolError> {
    let mut token = String::new();
    io::stdin()
        .read_line(&mut token)
        .map_err(|_| AgentProtocolError::TokenInput)?;
    let token = token.trim().to_owned();
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(AgentProtocolError::InvalidToken);
    }
    Ok(token)
}

pub fn enroll(
    node_id: Uuid,
    control_plane_url: &str,
    identity_dir: &Path,
) -> Result<EnrollmentSummary, AgentProtocolError> {
    validate_https_endpoint(control_plane_url)?;
    let token = read_enrollment_token()?;
    let csr_path = identity_dir.join("node.csr.pem");
    let key_path = identity_dir.join("node-private-key.pem");
    let csr_pem = fs::read_to_string(&csr_path)?;
    ensure_private_key_permissions(&key_path)?;
    let key_pem = fs::read(&key_path)?;
    let private_key = PKey::private_key_from_pem(&key_pem)
        .map_err(|_| AgentProtocolError::InvalidIdentity("private key"))?;

    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()?;
    let response = client
        .post(api_url(control_plane_url, "/v1/nodes/enroll"))
        .json(&serde_json::json!({
            "token": token,
            "csr_pem": csr_pem,
        }))
        .send()?;
    if !response.status().is_success() {
        return Err(AgentProtocolError::HttpStatus(response.status()));
    }
    let enrollment: EnrollmentResponse = response.json()?;
    if enrollment.node_id != node_id {
        return Err(AgentProtocolError::InvalidIdentity(
            "server returned a different node ID",
        ));
    }

    let certificate = X509::from_pem(enrollment.certificate_pem.as_bytes())
        .map_err(|_| AgentProtocolError::Certificate)?;
    let certificate_key = certificate
        .public_key()
        .map_err(|_| AgentProtocolError::Certificate)?;
    let private_public = private_key
        .public_key_to_der()
        .map_err(|_| AgentProtocolError::Certificate)?;
    let certificate_public = certificate_key
        .public_key_to_der()
        .map_err(|_| AgentProtocolError::Certificate)?;
    if private_public != certificate_public {
        return Err(AgentProtocolError::InvalidIdentity(
            "issued certificate does not match the local private key",
        ));
    }

    let certificate_path = identity_dir.join("node-client-cert.pem");
    let mut certificate_file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&certificate_path)?;
    certificate_file.write_all(enrollment.certificate_pem.as_bytes())?;
    certificate_file.sync_all()?;

    Ok(EnrollmentSummary {
        node_id,
        certificate_path,
        fingerprint_sha256: enrollment.fingerprint_sha256,
        serial_number: enrollment.serial_number,
        not_after: enrollment.not_after,
    })
}

#[cfg(unix)]
fn ensure_private_key_permissions(path: &Path) -> Result<(), AgentProtocolError> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = fs::metadata(path)?;
    if metadata.permissions().mode() & 0o077 != 0 {
        return Err(AgentProtocolError::InvalidIdentity(
            "private key permissions must be owner-only (0600)",
        ));
    }
    Ok(())
}

#[cfg(not(unix))]
fn ensure_private_key_permissions(_path: &Path) -> Result<(), AgentProtocolError> {
    Ok(())
}

pub struct AgentSession {
    client: reqwest::blocking::Client,
    agent_url: String,
}

impl AgentSession {
    pub fn connect(
        agent_url: &str,
        certificate_path: &Path,
        private_key_path: &Path,
    ) -> Result<Self, AgentProtocolError> {
        validate_https_endpoint(agent_url)?;
        ensure_private_key_permissions(private_key_path)?;
        let certificate = fs::read(certificate_path)?;
        let private_key = fs::read(private_key_path)?;
        let mut identity_pem = certificate;
        identity_pem.extend_from_slice(b"\n");
        identity_pem.extend_from_slice(&private_key);
        let identity = reqwest::Identity::from_pem(&identity_pem).map_err(|_| {
            AgentProtocolError::InvalidIdentity("client certificate/private key pair")
        })?;
        let client = reqwest::blocking::Client::builder()
            .identity(identity)
            .timeout(Duration::from_secs(20))
            .build()?;
        Ok(Self {
            client,
            agent_url: agent_url.trim_end_matches('/').to_owned(),
        })
    }

    pub fn heartbeat(&self, agent_version: &str) -> Result<HeartbeatResponse, AgentProtocolError> {
        if agent_version.is_empty()
            || agent_version.len() > 64
            || !agent_version.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(AgentProtocolError::InvalidIdentity(
                "agent version must be 1-64 printable ASCII bytes",
            ));
        }
        let response = self
            .client
            .post(api_url(&self.agent_url, "/v1/agent/heartbeat"))
            .json(&HeartbeatRequest {
                message_id: Uuid::new_v4(),
                agent_version: agent_version.to_owned(),
            })
            .send()?;
        if !response.status().is_success() {
            return Err(AgentProtocolError::HttpStatus(response.status()));
        }
        Ok(response.json()?)
    }

    pub fn inventory(&self) -> Result<InventoryResponse, AgentProtocolError> {
        let inventory = serde_json::to_value(HostInventory::collect())?;
        let response = self
            .client
            .post(api_url(&self.agent_url, "/v1/agent/inventory"))
            .json(&InventoryRequest {
                message_id: Uuid::new_v4(),
                inventory,
            })
            .send()?;
        if !response.status().is_success() {
            return Err(AgentProtocolError::HttpStatus(response.status()));
        }
        Ok(response.json()?)
    }
}

pub fn send_heartbeat(
    agent_url: &str,
    certificate_path: &Path,
    private_key_path: &Path,
    agent_version: &str,
) -> Result<HeartbeatResponse, AgentProtocolError> {
    AgentSession::connect(agent_url, certificate_path, private_key_path)?.heartbeat(agent_version)
}

pub fn send_inventory(
    agent_url: &str,
    certificate_path: &Path,
    private_key_path: &Path,
) -> Result<InventoryResponse, AgentProtocolError> {
    AgentSession::connect(agent_url, certificate_path, private_key_path)?.inventory()
}

#[cfg(test)]
mod tests {
    use super::{api_url, validate_https_endpoint, AgentProtocolError};

    #[test]
    fn accepts_https_endpoint_without_credentials() {
        assert!(validate_https_endpoint("https://agents.example.test").is_ok());
    }

    #[test]
    fn rejects_http_endpoint() {
        assert!(matches!(
            validate_https_endpoint("http://agents.example.test"),
            Err(AgentProtocolError::InvalidEndpoint)
        ));
    }

    #[test]
    fn rejects_endpoint_with_embedded_credentials() {
        assert!(validate_https_endpoint("https://user:pass@agents.example.test").is_err());
    }

    #[test]
    fn rejects_endpoint_with_query_or_fragment() {
        assert!(validate_https_endpoint("https://agents.example.test?token=x").is_err());
        assert!(validate_https_endpoint("https://agents.example.test/#fragment").is_err());
    }

    #[test]
    fn appends_api_path_without_duplicate_slash() {
        assert_eq!(
            api_url("https://agents.example.test/", "/v1/agent/heartbeat"),
            "https://agents.example.test/v1/agent/heartbeat"
        );
    }
}
