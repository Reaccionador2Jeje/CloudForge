use axum::{extract::State, http::StatusCode, Extension, Json};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::{auth::AuthenticatedUser, error::ApiError, instances::AppState};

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

/// Lists registered nodes for the local control-plane console.
/// This is read-only: it cannot enroll, activate, or revoke nodes.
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
    use super::validate_node_name;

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
}
