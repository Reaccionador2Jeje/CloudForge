use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{auth::AuthenticatedUser, error::ApiError, instances::AppState};

#[derive(Debug, Serialize, FromRow)]
pub struct ObjectBucket {
    pub id: Uuid,
    pub name: String,
    pub region: String,
    pub provider: String,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateBucketRequest {
    pub name: String,
    #[serde(default = "default_region")]
    pub region: String,
}

fn default_region() -> String {
    "auto".to_owned()
}

fn validate_bucket_name(value: &str) -> Result<&str, ApiError> {
    let valid = (3..=63).contains(&value.len())
        && value.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && value.as_bytes().last().is_some_and(u8::is_ascii_lowercase)
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !value.contains("--")
        && value.parse::<std::net::IpAddr>().is_err();

    if !valid {
        return Err(ApiError::Validation(
            "Bucket name must be 3-63 lowercase letters, digits or hyphens, start and end with a letter, and not resemble an IP address".to_owned(),
        ));
    }
    Ok(value)
}

pub async fn list_buckets(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
) -> Result<Json<Vec<ObjectBucket>>, ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let buckets = sqlx::query_as::<_, ObjectBucket>(
        "SELECT id, name, region, provider, status, created_at, updated_at
         FROM object_storage_buckets
         WHERE user_id = $1
         ORDER BY created_at DESC
         LIMIT 100",
    )
    .bind(user.id)
    .fetch_all(pool)
    .await?;
    Ok(Json(buckets))
}

pub async fn create_bucket(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(request): Json<CreateBucketRequest>,
) -> Result<(StatusCode, Json<ObjectBucket>), ApiError> {
    let name = validate_bucket_name(request.name.trim())?;
    let region = request.region.trim();
    if region.is_empty()
        || region.len() > 32
        || !region
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(ApiError::Validation(
            "region must be 1-32 ASCII letters, digits or hyphens".to_owned(),
        ));
    }

    // This milestone stores tenant-owned bucket intent only. It never reports
    // a bucket as ready until an actual S3-compatible provider is configured.
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let bucket = sqlx::query_as::<_, ObjectBucket>(
        "INSERT INTO object_storage_buckets (user_id, name, region)
         VALUES ($1, $2, $3)
         ON CONFLICT (user_id, name) DO NOTHING
         RETURNING id, name, region, provider, status, created_at, updated_at",
    )
    .bind(user.id)
    .bind(name)
    .bind(region)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        ApiError::Conflict("A bucket with this name already exists in your account".to_owned())
    })?;

    sqlx::query(
        "INSERT INTO audit_events
            (actor_user_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'storage.bucket.created', 'object_bucket', $2, 'success',
                 jsonb_build_object('name', $3, 'region', $4, 'provider', 'unconfigured'))",
    )
    .bind(user.id)
    .bind(bucket.id.to_string())
    .bind(&bucket.name)
    .bind(&bucket.region)
    .execute(pool)
    .await?;

    Ok((StatusCode::CREATED, Json(bucket)))
}

pub async fn delete_bucket(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let result = sqlx::query(
        "DELETE FROM object_storage_buckets
         WHERE id = $1 AND user_id = $2 AND status = 'pending_provider'",
    )
    .bind(id)
    .bind(user.id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM object_storage_buckets WHERE id = $1 AND user_id = $2)",
        )
        .bind(id)
        .bind(user.id)
        .fetch_one(pool)
        .await?;
        if exists {
            return Err(ApiError::Conflict(
                "Only buckets that have not been provisioned by a storage provider can be deleted through this metadata API".to_owned(),
            ));
        }
        return Err(ApiError::NotFound("object bucket was not found".to_owned()));
    }

    sqlx::query(
        "INSERT INTO audit_events
            (actor_user_id, event_type, resource_type, resource_id, outcome)
         VALUES ($1, 'storage.bucket.deleted', 'object_bucket', $2, 'success')",
    )
    .bind(user.id)
    .bind(id.to_string())
    .execute(pool)
    .await?;

    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::validate_bucket_name;

    #[test]
    fn accepts_valid_bucket_names() {
        for name in ["assets-prod", "site2026", "a-bucket-01"] {
            assert!(validate_bucket_name(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn rejects_invalid_bucket_names() {
        for name in [
            "ab",
            "UpperCase",
            "-starts-wrong",
            "ends-wrong-",
            "has_underscore",
            "192.168.1.1",
            "two--hyphens",
        ] {
            assert!(validate_bucket_name(name).is_err(), "{name}");
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct PresignObjectRequest {
    pub key: String,
    pub method: String,
    pub content_type: Option<String>,
    pub content_length: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct PresignedObjectResponse {
    pub url: String,
    pub method: String,
    pub expires_in: u32,
    pub headers: std::collections::BTreeMap<String, String>,
}

#[derive(Clone)]
struct S3CompatibleConfig {
    endpoint: url::Url,
    bucket: String,
    region: String,
    access_key: String,
    secret_key: String,
}

impl S3CompatibleConfig {
    fn from_env() -> Result<Self, ApiError> {
        let endpoint_value = std::env::var("CLOUDFORGE_S3_ENDPOINT")
            .map_err(|_| ApiError::StorageProviderNotConfigured)?;
        let bucket = std::env::var("CLOUDFORGE_S3_BUCKET")
            .map_err(|_| ApiError::StorageProviderNotConfigured)?;
        let access_key = std::env::var("CLOUDFORGE_S3_ACCESS_KEY_ID")
            .map_err(|_| ApiError::StorageProviderNotConfigured)?;
        let secret_key = std::env::var("CLOUDFORGE_S3_SECRET_ACCESS_KEY")
            .map_err(|_| ApiError::StorageProviderNotConfigured)?;
        let region = std::env::var("CLOUDFORGE_S3_REGION").unwrap_or_else(|_| "auto".to_owned());

        let endpoint =
            url::Url::parse(&endpoint_value).map_err(|_| ApiError::StorageProviderNotConfigured)?;
        let host = endpoint.host_str().unwrap_or_default();
        let local_http = endpoint.scheme() == "http"
            && (host == "localhost" || host == "127.0.0.1" || host == "::1");
        if (endpoint.scheme() != "https" && !local_http)
            || host.is_empty()
            || endpoint.username() != ""
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || bucket.trim().is_empty()
            || access_key.trim().is_empty()
            || secret_key.is_empty()
            || region.is_empty()
            || region.len() > 64
            || !region
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            || validate_bucket_name(&bucket).is_err()
        {
            return Err(ApiError::StorageProviderNotConfigured);
        }

        Ok(Self {
            endpoint,
            bucket,
            region,
            access_key,
            secret_key,
        })
    }
}

fn validate_object_key(value: &str) -> Result<&str, ApiError> {
    if value.is_empty()
        || value.len() > 1024
        || value.starts_with('/')
        || value.contains('\\')
        || value.chars().any(char::is_control)
        || value
            .split('/')
            .any(|segment| segment == "." || segment == "..")
    {
        return Err(ApiError::Validation(
            "Object key must be 1-1024 bytes, relative, and contain no control characters or dot path segments".to_owned(),
        ));
    }
    Ok(value)
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn percent_encode_path(value: &str) -> String {
    value
        .split('/')
        .map(percent_encode)
        .collect::<Vec<_>>()
        .join("/")
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(HEX[(byte >> 4) as usize] as char);
        output.push(HEX[(byte & 0x0f) as usize] as char);
    }
    output
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> Result<Vec<u8>, ApiError> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;

    let mut mac = Hmac::<Sha256>::new_from_slice(key).map_err(|_| ApiError::Internal)?;
    mac.update(message);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn canonical_query(parameters: &[(String, String)]) -> String {
    let mut encoded: Vec<(String, String)> = parameters
        .iter()
        .map(|(key, value)| (percent_encode(key), percent_encode(value)))
        .collect();
    encoded.sort();
    encoded
        .into_iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn presign_s3_request(
    config: &S3CompatibleConfig,
    method: &str,
    object_key: &str,
    content_length: Option<u64>,
    content_type: Option<&str>,
) -> Result<String, ApiError> {
    use chrono::Utc;
    use sha2::{Digest, Sha256};

    const EXPIRES_SECONDS: u32 = 900;
    let now = Utc::now();
    let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = now.format("%Y%m%d").to_string();
    let scope = format!("{date_stamp}/{}/s3/aws4_request", config.region);
    let credential = format!("{}/{scope}", config.access_key);

    let host_name = config
        .endpoint
        .host_str()
        .ok_or(ApiError::StorageProviderNotConfigured)?;
    let authority = match config.endpoint.port() {
        Some(port) => {
            if host_name.contains(':') {
                format!("[{host_name}]:{port}")
            } else {
                format!("{host_name}:{port}")
            }
        }
        None if host_name.contains(':') => format!("[{host_name}]"),
        None => host_name.to_owned(),
    };

    let base_path = config.endpoint.path().trim_end_matches('/');
    let canonical_uri = format!(
        "{base_path}/{}/{}",
        percent_encode(&config.bucket),
        percent_encode_path(object_key)
    );
    let mut signed_headers = vec![("host".to_owned(), authority.clone())];
    if let Some(length) = content_length {
        signed_headers.push(("content-length".to_owned(), length.to_string()));
    }
    if let Some(value) = content_type {
        signed_headers.push(("content-type".to_owned(), value.trim().to_owned()));
    }
    signed_headers.sort_by(|left, right| left.0.cmp(&right.0));
    let signed_header_names = signed_headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers = signed_headers
        .iter()
        .map(|(name, value)| format!("{name}:{value}\n"))
        .collect::<String>();

    let mut parameters = vec![
        ("X-Amz-Algorithm".to_owned(), "AWS4-HMAC-SHA256".to_owned()),
        ("X-Amz-Credential".to_owned(), credential),
        ("X-Amz-Date".to_owned(), amz_date),
        ("X-Amz-Expires".to_owned(), EXPIRES_SECONDS.to_string()),
        (
            "X-Amz-SignedHeaders".to_owned(),
            signed_header_names.clone(),
        ),
    ];
    let query = canonical_query(&parameters);
    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{query}\n{canonical_headers}\n{signed_header_names}\nUNSIGNED-PAYLOAD"
    );
    let request_hash = hex_encode(&Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{request_hash}",
        now.format("%Y%m%dT%H%M%SZ")
    );

    let date_key = hmac_sha256(
        format!("AWS4{}", config.secret_key).as_bytes(),
        date_stamp.as_bytes(),
    )?;
    let region_key = hmac_sha256(&date_key, config.region.as_bytes())?;
    let service_key = hmac_sha256(&region_key, b"s3")?;
    let signing_key = hmac_sha256(&service_key, b"aws4_request")?;
    let signature = hex_encode(&hmac_sha256(&signing_key, string_to_sign.as_bytes())?);
    parameters.push(("X-Amz-Signature".to_owned(), signature));
    let final_query = canonical_query(&parameters);

    let signed_url = format!(
        "{}://{}{}?{}",
        config.endpoint.scheme(),
        authority,
        canonical_uri,
        final_query
    );
    Ok(signed_url)
}

/// Returns a short-lived URL so object bytes move directly between the client
/// and the configured S3-compatible provider. The API never proxies file data.
pub async fn presign_object(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(bucket_id): Path<Uuid>,
    Json(request): Json<PresignObjectRequest>,
) -> Result<Json<PresignedObjectResponse>, ApiError> {
    let key = validate_object_key(&request.key)?;
    let method = request.method.trim().to_ascii_uppercase();
    if !matches!(method.as_str(), "PUT" | "GET" | "DELETE") {
        return Err(ApiError::Validation(
            "method must be PUT, GET or DELETE".to_owned(),
        ));
    }

    let content_type = request.content_type.as_deref().map(str::trim);
    if content_type.is_some_and(|value| {
        value.is_empty() || value.len() > 128 || value.chars().any(char::is_control)
    }) {
        return Err(ApiError::Validation(
            "content_type must be 1-128 printable characters".to_owned(),
        ));
    }
    let content_length = request.content_length;
    if method == "PUT" {
        if !content_length.is_some_and(|length| (1..=104_857_600).contains(&length)) {
            return Err(ApiError::Validation(
                "PUT requires content_length between 1 byte and 100 MiB".to_owned(),
            ));
        }
    } else if content_length.is_some() || content_type.is_some() {
        return Err(ApiError::Validation(
            "content_length and content_type are only valid for PUT".to_owned(),
        ));
    }

    let config = S3CompatibleConfig::from_env()?;
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let bucket_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(
            SELECT 1 FROM object_storage_buckets
            WHERE id = $1 AND user_id = $2
        )",
    )
    .bind(bucket_id)
    .bind(user.id)
    .fetch_one(pool)
    .await?;

    if !bucket_exists {
        return Err(ApiError::NotFound("object bucket was not found".to_owned()));
    }

    let provider_key = format!("accounts/{}/buckets/{}/{}", user.id, bucket_id, key);
    let url = presign_s3_request(
        &config,
        &method,
        &provider_key,
        content_length,
        content_type,
    )?;

    sqlx::query(
        "UPDATE object_storage_buckets
         SET provider = 's3-compatible', status = 'ready', updated_at = NOW()
         WHERE id = $1 AND user_id = $2",
    )
    .bind(bucket_id)
    .bind(user.id)
    .execute(pool)
    .await?;

    sqlx::query(
        "INSERT INTO audit_events
            (actor_user_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, $2, 'object_bucket', $3, 'success',
                 jsonb_build_object('key', $4, 'provider', 's3-compatible'))",
    )
    .bind(user.id)
    .bind(format!("storage.object.{}", method.to_ascii_lowercase()))
    .bind(bucket_id.to_string())
    .bind(key)
    .execute(pool)
    .await?;

    let mut headers = std::collections::BTreeMap::new();
    if let Some(length) = content_length {
        headers.insert("Content-Length".to_owned(), length.to_string());
    }
    if let Some(content_type) = content_type {
        headers.insert("Content-Type".to_owned(), content_type.to_owned());
    }

    Ok(Json(PresignedObjectResponse {
        url,
        method,
        expires_in: 900,
        headers,
    }))
}

#[cfg(test)]
mod object_key_tests {
    use super::{percent_encode, validate_object_key};

    #[test]
    fn validates_nested_object_keys() {
        assert!(validate_object_key("images/logo.svg").is_ok());
        assert!(validate_object_key("releases/v1.0/app.tar.gz").is_ok());
    }

    #[test]
    fn rejects_unsafe_object_keys() {
        for key in [
            "",
            "/absolute",
            "../secret",
            "folder/../secret",
            "bad\\0key",
            "back\\\\slash",
        ] {
            assert!(validate_object_key(key).is_err(), "{key:?}");
        }
    }

    #[test]
    fn uses_rfc3986_percent_encoding() {
        assert_eq!(percent_encode("hello world+file"), "hello%20world%2Bfile");
    }
}
