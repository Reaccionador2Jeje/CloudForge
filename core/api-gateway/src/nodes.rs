use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Extension, Json,
};
use chrono::{DateTime, Duration, Utc};
use openssl::{
    asn1::{Asn1Integer, Asn1Time},
    bn::{BigNum, MsbOption},
    hash::MessageDigest,
    pkey::PKey,
    x509::{
        extension::{BasicConstraints, ExtendedKeyUsage, KeyUsage},
        X509Builder, X509Req,
    },
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{auth::AuthenticatedUser, error::ApiError, instances::AppState};

const ENROLLMENT_TOKEN_MINUTES: i64 = 15;
const MAX_CSR_BYTES: usize = 32 * 1024;
const MAX_INVENTORY_BYTES: usize = 64 * 1024;
const MAX_INVENTORY_FIELDS: usize = 64;

/// Public-safe node registry view. Certificate fingerprints are never returned.
#[derive(Debug, Serialize, FromRow)]
pub struct NodeSummary {
    pub id: Uuid,
    pub name: String,
    pub status: String,
    pub agent_version: Option<String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateNodeRequest {
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct EnrollmentTokenResponse {
    pub node_id: Uuid,
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct EnrollNodeRequest {
    pub token: String,
    pub csr_pem: String,
}

#[derive(Debug, Serialize)]
pub struct EnrollNodeResponse {
    pub node_id: Uuid,
    pub certificate_pem: String,
    pub fingerprint_sha256: String,
    pub serial_number: String,
    pub not_after: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct HeartbeatRequest {
    pub message_id: Uuid,
    pub agent_version: String,
}

#[derive(Debug, Serialize)]
pub struct HeartbeatResponse {
    pub accepted: bool,
    pub received_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct InventoryRequest {
    pub message_id: Uuid,
    pub inventory: Value,
}

#[derive(Debug, Serialize)]
pub struct InventoryResponse {
    pub accepted: bool,
    pub received_at: DateTime<Utc>,
    pub bytes: usize,
}

fn validate_node_name(name: &str) -> Result<&str, ApiError> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && name
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .as_bytes()
            .last()
            .is_some_and(u8::is_ascii_alphanumeric);

    if !valid {
        return Err(ApiError::Validation(
            "Node name must be 1-63 lowercase letters, digits, or hyphens, and start/end with a letter or digit."
                .to_owned(),
        ));
    }

    Ok(name)
}

fn hash_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

fn new_enrollment_token() -> String {
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Registers a pending node. Only users with the nodes:create permission can call this.
pub async fn create_node(
    State(state): State<AppState>,
    Extension(actor): Extension<AuthenticatedUser>,
    Json(request): Json<CreateNodeRequest>,
) -> Result<(StatusCode, Json<NodeSummary>), ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let name = validate_node_name(&request.name)?;
    let node_id = Uuid::new_v4();

    let mut transaction = pool.begin().await?;
    let node = sqlx::query_as::<_, NodeSummary>(
        "INSERT INTO nodes (id, name, status)
         VALUES ($1, $2, 'pending')
         RETURNING id, name, status, agent_version, last_seen_at, created_at",
    )
    .bind(node_id)
    .bind(name)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|error| {
        if let sqlx::Error::Database(database_error) = &error {
            if database_error.code().as_deref() == Some("23505") {
                return ApiError::Conflict(
                    "A node with this name or identity already exists.".to_owned(),
                );
            }
        }
        ApiError::Database(error)
    })?;

    sqlx::query(
        "INSERT INTO audit_events (actor_user_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'node.created', 'node', $2, 'success', jsonb_build_object('name', $3))",
    )
    .bind(actor.id)
    .bind(node.id.to_string())
    .bind(&node.name)
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok((StatusCode::CREATED, Json(node)))
}

/// Issues a short-lived, single-use token. Only its SHA-256 hash is persisted.
pub async fn issue_enrollment_token(
    State(state): State<AppState>,
    Extension(actor): Extension<AuthenticatedUser>,
    Path(node_id): Path<Uuid>,
) -> Result<(StatusCode, Json<EnrollmentTokenResponse>), ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let token = new_enrollment_token();
    let expires_at = Utc::now() + Duration::minutes(ENROLLMENT_TOKEN_MINUTES);
    let mut transaction = pool.begin().await?;

    let node_status: Option<String> =
        sqlx::query_scalar("SELECT status FROM nodes WHERE id = $1 FOR UPDATE")
            .bind(node_id)
            .fetch_optional(&mut *transaction)
            .await?;
    if node_status.as_deref() != Some("pending") {
        transaction.rollback().await?;
        return Err(ApiError::Conflict(
            "Only pending nodes can receive enrollment tokens".to_owned(),
        ));
    }

    sqlx::query(
        "INSERT INTO node_enrollment_tokens
            (node_id, token_hash, issued_by_user_id, expires_at)
         VALUES ($1, $2, $3, $4)",
    )
    .bind(node_id)
    .bind(hash_token(&token))
    .bind(actor.id)
    .bind(expires_at)
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        "INSERT INTO audit_events (actor_user_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'node.enrollment_token.issued', 'node', $2, 'success',
                 jsonb_build_object('expires_at', $3))",
    )
    .bind(actor.id)
    .bind(node_id.to_string())
    .bind(expires_at)
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(EnrollmentTokenResponse {
            node_id,
            token,
            expires_at,
        }),
    ))
}

fn sign_node_csr(csr_pem: &str, node_id: Uuid) -> Result<(String, String, String), ApiError> {
    if csr_pem.len() > MAX_CSR_BYTES {
        return Err(ApiError::Validation(
            "CSR exceeds the 32 KiB limit".to_owned(),
        ));
    }

    let csr = X509Req::from_pem(csr_pem.as_bytes())
        .map_err(|_| ApiError::Validation("CSR is not valid PEM".to_owned()))?;
    let public_key = csr
        .public_key()
        .map_err(|_| ApiError::Validation("CSR public key is invalid".to_owned()))?;
    if public_key.bits() < 2048 || !csr.verify(&public_key).unwrap_or(false) {
        return Err(ApiError::Validation(
            "CSR proof-of-possession failed or its public key is too small".to_owned(),
        ));
    }

    let common_name = csr
        .subject_name()
        .entries_by_nid(openssl::nid::Nid::COMMONNAME)
        .next()
        .and_then(|entry| entry.data().to_string().ok())
        .map(|value| value.to_string());
    if common_name.as_deref() != Some(node_id.to_string().as_str()) {
        return Err(ApiError::Validation(
            "CSR commonName must equal the assigned node UUID".to_owned(),
        ));
    }

    let cert_path =
        std::env::var("CLOUDFORGE_NODE_CA_CERT_PATH").map_err(|_| ApiError::BootstrapDisabled)?;
    let key_path =
        std::env::var("CLOUDFORGE_NODE_CA_KEY_PATH").map_err(|_| ApiError::BootstrapDisabled)?;
    let ca_cert = openssl::x509::X509::from_pem(
        &std::fs::read(cert_path).map_err(|_| ApiError::BootstrapDisabled)?,
    )
    .map_err(|_| ApiError::BootstrapDisabled)?;
    let ca_key = PKey::private_key_from_pem(
        &std::fs::read(key_path).map_err(|_| ApiError::BootstrapDisabled)?,
    )
    .map_err(|_| ApiError::BootstrapDisabled)?;
    let certificate_public_key = ca_cert
        .public_key()
        .map_err(|_| ApiError::BootstrapDisabled)?;
    let signer_public_key = ca_key
        .public_key_to_der()
        .map_err(|_| ApiError::BootstrapDisabled)?;
    let certificate_public_key = certificate_public_key
        .public_key_to_der()
        .map_err(|_| ApiError::BootstrapDisabled)?;
    if signer_public_key != certificate_public_key {
        return Err(ApiError::BootstrapDisabled);
    }

    let mut serial_bn = BigNum::new().map_err(|_| ApiError::Internal)?;
    serial_bn
        .rand(128, MsbOption::MAYBE_ZERO, false)
        .map_err(|_| ApiError::Internal)?;
    let serial = Asn1Integer::from_bn(&serial_bn).map_err(|_| ApiError::Internal)?;
    let mut builder = X509Builder::new().map_err(|_| ApiError::Internal)?;
    builder.set_version(2).map_err(|_| ApiError::Internal)?;
    builder
        .set_serial_number(&serial)
        .map_err(|_| ApiError::Internal)?;
    builder
        .set_subject_name(csr.subject_name())
        .map_err(|_| ApiError::Internal)?;
    builder
        .set_issuer_name(ca_cert.subject_name())
        .map_err(|_| ApiError::Internal)?;
    builder
        .set_pubkey(&public_key)
        .map_err(|_| ApiError::Internal)?;
    let not_before = Asn1Time::days_from_now(0).map_err(|_| ApiError::Internal)?;
    let not_after = Asn1Time::days_from_now(90).map_err(|_| ApiError::Internal)?;
    builder
        .set_not_before(&not_before)
        .map_err(|_| ApiError::Internal)?;
    builder
        .set_not_after(&not_after)
        .map_err(|_| ApiError::Internal)?;
    builder
        .append_extension(
            BasicConstraints::new()
                .critical()
                .build()
                .map_err(|_| ApiError::Internal)?,
        )
        .map_err(|_| ApiError::Internal)?;
    builder
        .append_extension(
            KeyUsage::new()
                .critical()
                .digital_signature()
                .build()
                .map_err(|_| ApiError::Internal)?,
        )
        .map_err(|_| ApiError::Internal)?;
    builder
        .append_extension(
            ExtendedKeyUsage::new()
                .client_auth()
                .build()
                .map_err(|_| ApiError::Internal)?,
        )
        .map_err(|_| ApiError::Internal)?;
    builder
        .sign(&ca_key, MessageDigest::sha256())
        .map_err(|_| ApiError::Internal)?;
    let certificate = builder.build();
    let digest = certificate
        .digest(MessageDigest::sha256())
        .map_err(|_| ApiError::Internal)?;
    let fingerprint = digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let serial_number = certificate
        .serial_number()
        .to_bn()
        .and_then(|value| value.to_hex_str())
        .map_err(|_| ApiError::Internal)?
        .to_string();
    let pem = String::from_utf8(certificate.to_pem().map_err(|_| ApiError::Internal)?)
        .map_err(|_| ApiError::Internal)?;
    Ok((pem, fingerprint, serial_number))
}

/// Consumes the token atomically and binds the CA-signed public certificate to one node.
/// The node generates and retains its private key; only its CSR is sent to this endpoint.
pub async fn enroll_node(
    State(state): State<AppState>,
    Json(request): Json<EnrollNodeRequest>,
) -> Result<(StatusCode, Json<EnrollNodeResponse>), ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    if request.token.len() != 64 || !request.token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ApiError::Unauthorized);
    }

    let token_hash = hash_token(&request.token);
    let node_id: Uuid = sqlx::query_scalar(
        "SELECT t.node_id
         FROM node_enrollment_tokens t
         JOIN nodes n ON n.id = t.node_id
         WHERE t.token_hash = $1 AND t.consumed_at IS NULL
           AND t.revoked_at IS NULL AND t.expires_at > NOW()
           AND n.status = 'pending'",
    )
    .bind(&token_hash)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::Unauthorized)?;

    let (certificate_pem, fingerprint, serial_number) = sign_node_csr(&request.csr_pem, node_id)?;
    let not_after = Utc::now() + Duration::days(90);
    let mut transaction = pool.begin().await?;

    let consumed_node: Option<Uuid> = sqlx::query_scalar(
        "UPDATE node_enrollment_tokens
         SET consumed_at = NOW()
         WHERE token_hash = $1 AND consumed_at IS NULL
           AND revoked_at IS NULL AND expires_at > NOW()
         RETURNING node_id",
    )
    .bind(&token_hash)
    .fetch_optional(&mut *transaction)
    .await?;
    if consumed_node != Some(node_id) {
        transaction.rollback().await?;
        return Err(ApiError::Unauthorized);
    }

    let locked_node: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM nodes WHERE id = $1 AND status = 'pending' FOR UPDATE")
            .bind(node_id)
            .fetch_optional(&mut *transaction)
            .await?;
    if locked_node != Some(node_id) {
        transaction.rollback().await?;
        return Err(ApiError::Conflict("Node is no longer pending".to_owned()));
    }

    sqlx::query(
        "INSERT INTO node_certificates
            (node_id, fingerprint_sha256, serial_number, not_before, not_after, status)
         VALUES ($1, $2, $3, NOW(), $4, 'active')",
    )
    .bind(node_id)
    .bind(&fingerprint)
    .bind(&serial_number)
    .bind(not_after)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "UPDATE nodes SET status = 'active', certificate_fingerprint_sha256 = $2, updated_at = NOW()
         WHERE id = $1",
    )
    .bind(node_id)
    .bind(&fingerprint)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_node_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'node.enrolled', 'node', $2, 'success',
                 jsonb_build_object('fingerprint_sha256', $3, 'serial_number', $4))",
    )
    .bind(node_id)
    .bind(node_id.to_string())
    .bind(&fingerprint)
    .bind(&serial_number)
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(EnrollNodeResponse {
            node_id,
            certificate_pem,
            fingerprint_sha256: fingerprint,
            serial_number,
            not_after,
        }),
    ))
}

fn verified_fingerprint(headers: &HeaderMap) -> Result<String, ApiError> {
    let value = headers
        .get("X-CloudForge-Verified-Client-Fingerprint")
        .and_then(|value| value.to_str().ok())
        .ok_or(ApiError::Unauthorized)?;
    let normalized = value.replace(':', "").to_ascii_lowercase();
    if normalized.len() != 64 || !normalized.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ApiError::Unauthorized);
    }
    Ok(normalized)
}

async fn authenticated_node(state: &AppState, headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let fingerprint = verified_fingerprint(headers)?;
    sqlx::query_scalar(
        "SELECT n.id
         FROM nodes n
         JOIN node_certificates c ON c.node_id = n.id
         WHERE n.status = 'active'
           AND n.certificate_fingerprint_sha256 = $1
           AND c.fingerprint_sha256 = $1
           AND c.status = 'active'
           AND c.not_before <= NOW() AND c.not_after > NOW()",
    )
    .bind(fingerprint)
    .fetch_optional(pool)
    .await?
    .ok_or(ApiError::Unauthorized)
}

async fn record_agent_message(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    node_id: Uuid,
    message_id: Uuid,
    message_type: &str,
) -> Result<DateTime<Utc>, ApiError> {
    let inserted: Option<Uuid> = sqlx::query_scalar(
        "INSERT INTO node_agent_messages (node_id, message_id, message_type)
         VALUES ($1, $2, $3)
         ON CONFLICT (node_id, message_id) DO NOTHING
         RETURNING node_id",
    )
    .bind(node_id)
    .bind(message_id)
    .bind(message_type)
    .fetch_optional(&mut **transaction)
    .await?;
    if inserted.is_none() {
        return Err(ApiError::Conflict("Replayed agent message ID".to_owned()));
    }
    let received_at: DateTime<Utc> = sqlx::query_scalar(
        "SELECT received_at FROM node_agent_messages WHERE node_id = $1 AND message_id = $2",
    )
    .bind(node_id)
    .bind(message_id)
    .fetch_one(&mut **transaction)
    .await?;
    Ok(received_at)
}

/// Agent-only endpoint. Identity is derived from Caddy's verified TLS peer certificate.
pub async fn heartbeat(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<HeartbeatRequest>,
) -> Result<Json<HeartbeatResponse>, ApiError> {
    if request.agent_version.trim().is_empty()
        || request.agent_version.len() > 64
        || !request
            .agent_version
            .bytes()
            .all(|byte| byte.is_ascii_graphic())
    {
        return Err(ApiError::Validation(
            "agent_version must be 1-64 printable ASCII bytes".to_owned(),
        ));
    }
    let node_id = authenticated_node(&state, &headers).await?;
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let mut transaction = pool.begin().await?;
    let received_at =
        record_agent_message(&mut transaction, node_id, request.message_id, "heartbeat").await?;
    sqlx::query(
        "UPDATE nodes SET last_seen_at = $2, agent_version = $3, updated_at = NOW()
         WHERE id = $1 AND status = 'active'",
    )
    .bind(node_id)
    .bind(received_at)
    .bind(request.agent_version)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_node_id, event_type, resource_type, resource_id, outcome)
         VALUES ($1, 'node.heartbeat.accepted', 'node', $2, 'success')",
    )
    .bind(node_id)
    .bind(node_id.to_string())
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Json(HeartbeatResponse {
        accepted: true,
        received_at,
    }))
}

/// Inventory is capped at 64 KiB and 64 top-level fields before it is persisted.
pub async fn update_inventory(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<InventoryRequest>,
) -> Result<Json<InventoryResponse>, ApiError> {
    let Some(fields) = request.inventory.as_object() else {
        return Err(ApiError::Validation(
            "inventory must be a JSON object".to_owned(),
        ));
    };
    if fields.len() > MAX_INVENTORY_FIELDS {
        return Err(ApiError::Validation(
            "inventory exceeds 64 top-level fields".to_owned(),
        ));
    }
    let serialized = serde_json::to_vec(&request.inventory)
        .map_err(|_| ApiError::Validation("inventory is not serializable".to_owned()))?;
    if serialized.len() > MAX_INVENTORY_BYTES {
        return Err(ApiError::Validation(
            "inventory exceeds the 64 KiB limit".to_owned(),
        ));
    }

    let node_id = authenticated_node(&state, &headers).await?;
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let mut transaction = pool.begin().await?;
    let received_at =
        record_agent_message(&mut transaction, node_id, request.message_id, "inventory").await?;
    sqlx::query(
        "UPDATE nodes SET inventory = $2, last_seen_at = $3, updated_at = NOW()
         WHERE id = $1 AND status = 'active'",
    )
    .bind(node_id)
    .bind(request.inventory)
    .bind(received_at)
    .execute(&mut *transaction)
    .await?;
    sqlx::query(
        "INSERT INTO audit_events (actor_node_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'node.inventory.accepted', 'node', $2, 'success',
                 jsonb_build_object('bytes', $3))",
    )
    .bind(node_id)
    .bind(node_id.to_string())
    .bind(serialized.len() as i64)
    .execute(&mut *transaction)
    .await?;
    transaction.commit().await?;
    Ok(Json(InventoryResponse {
        accepted: true,
        received_at,
        bytes: serialized.len(),
    }))
}

/// Lists registered nodes for the local control-plane console.
pub async fn list_nodes(State(state): State<AppState>) -> Result<Json<Vec<NodeSummary>>, ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let nodes = sqlx::query_as::<_, NodeSummary>(
        "SELECT id, name, status, agent_version, last_seen_at, created_at
         FROM nodes ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    Ok(Json(nodes))
}

#[cfg(test)]
mod tests {
    use super::{hash_token, new_enrollment_token, validate_node_name};

    #[test]
    fn accepts_normal_node_names() {
        assert_eq!(validate_node_name("edge-01").unwrap(), "edge-01");
        assert_eq!(validate_node_name("node7").unwrap(), "node7");
    }

    #[test]
    fn rejects_invalid_node_names() {
        for name in [
            "",
            "UPPER",
            "-edge",
            "edge-",
            "edge node",
            "edge_01",
            "é",
            "a".repeat(64).as_str(),
        ] {
            assert!(validate_node_name(name).is_err(), "accepted {name:?}");
        }
    }

    #[test]
    fn enrollment_tokens_are_random_and_stored_only_as_hashes() {
        let token = new_enrollment_token();
        assert_eq!(token.len(), 64);
        assert_ne!(hash_token(&token), token);
        assert_eq!(hash_token(&token).len(), 64);
    }
}
