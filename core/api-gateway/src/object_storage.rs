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
