use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{auth::AuthenticatedUser, error::ApiError, instances::AppState};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationAction {
    Start,
    Stop,
    Restart,
}

impl OperationAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateOperationRequest {
    pub action: OperationAction,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ComputeOperation {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub action: String,
    pub status: String,
    pub execution_state: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

async fn owned_instance(pool: &PgPool, instance_id: Uuid, user_id: Uuid) -> Result<(), ApiError> {
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM instances
            WHERE id = $1 AND owner_user_id = $2
        )",
    )
    .bind(instance_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    if !exists {
        return Err(ApiError::NotFound("Instance not found".to_owned()));
    }
    Ok(())
}

pub async fn list_instance_operations(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(instance_id): Path<Uuid>,
) -> Result<Json<Vec<ComputeOperation>>, ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    owned_instance(pool, instance_id, user.id).await?;

    let operations = sqlx::query_as::<_, ComputeOperation>(
        "SELECT id, instance_id, action, status, execution_state, created_at, updated_at
         FROM compute_operations
         WHERE instance_id = $1 AND requested_by_user_id = $2
         ORDER BY created_at DESC",
    )
    .bind(instance_id)
    .bind(user.id)
    .fetch_all(pool)
    .await?;

    Ok(Json(operations))
}

pub async fn create_instance_operation(
    State(state): State<AppState>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(instance_id): Path<Uuid>,
    Json(request): Json<CreateOperationRequest>,
) -> Result<(StatusCode, Json<ComputeOperation>), ApiError> {
    let pool = state.pool.as_ref().ok_or(ApiError::DatabaseNotConfigured)?;
    let mut transaction = pool.begin().await?;

    let owned_instance: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM instances
         WHERE id = $1 AND owner_user_id = $2
         FOR UPDATE",
    )
    .bind(instance_id)
    .bind(user.id)
    .fetch_optional(&mut *transaction)
    .await?;

    if owned_instance.is_none() {
        transaction.rollback().await?;
        return Err(ApiError::NotFound("Instance not found".to_owned()));
    }

    let pending: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM compute_operations
            WHERE instance_id = $1 AND status = 'requested'
        )",
    )
    .bind(instance_id)
    .fetch_one(&mut *transaction)
    .await?;

    if pending {
        transaction.rollback().await?;
        return Err(ApiError::Conflict(
            "An operation is already awaiting secure node dispatch".to_owned(),
        ));
    }

    let operation = sqlx::query_as::<_, ComputeOperation>(
        "INSERT INTO compute_operations
            (instance_id, requested_by_user_id, action)
         VALUES ($1, $2, $3)
         RETURNING id, instance_id, action, status, execution_state, created_at, updated_at",
    )
    .bind(instance_id)
    .bind(user.id)
    .bind(request.action.as_str())
    .fetch_one(&mut *transaction)
    .await?;

    sqlx::query(
        "INSERT INTO audit_events
            (actor_user_id, event_type, resource_type, resource_id, outcome, details)
         VALUES ($1, 'compute.operation.requested', 'compute_operation', $2, 'success', $3)",
    )
    .bind(user.id)
    .bind(operation.id.to_string())
    .bind(serde_json::json!({
        "instance_id": instance_id,
        "action": request.action.as_str(),
        "execution_state": "not_dispatched"
    }))
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(operation)))
}

#[cfg(test)]
mod tests {
    use super::OperationAction;

    #[test]
    fn lifecycle_actions_are_explicit_and_serializable() {
        assert_eq!(
            serde_json::to_string(&OperationAction::Start).unwrap(),
            "\"start\""
        );
        assert_eq!(
            serde_json::to_string(&OperationAction::Stop).unwrap(),
            "\"stop\""
        );
        assert_eq!(
            serde_json::to_string(&OperationAction::Restart).unwrap(),
            "\"restart\""
        );
        assert!(serde_json::from_str::<OperationAction>("\"delete\"").is_err());
        assert!(serde_json::from_str::<OperationAction>("\"exec\"").is_err());
    }
}
