use sqlx::PgPool;
use sqlx::types::Json;

use crate::config::ChatCooldownSettings;
use crate::error::AppResult;

pub async fn get_chat_cooldowns(pool: &PgPool, chat_id: i64) -> AppResult<ChatCooldownSettings> {
    let stored: Option<Option<Json<ChatCooldownSettings>>> =
        sqlx::query_scalar("SELECT command_cooldowns FROM chats WHERE chat_id = $1")
            .bind(chat_id)
            .fetch_optional(pool)
            .await?;
    Ok(stored.flatten().map(|j| j.0).unwrap_or_default())
}

/// Atomically reads, mutates, and persists `chats.command_cooldowns` under a row lock so
/// concurrent admin updates in the same chat never overwrite each other.
pub async fn update_chat_cooldowns<F>(
    pool: &PgPool,
    chat_id: i64,
    mutate: F,
) -> AppResult<ChatCooldownSettings>
where
    F: FnOnce(&mut ChatCooldownSettings),
{
    let mut tx = pool.begin().await?;
    let stored: Option<Option<Json<ChatCooldownSettings>>> =
        sqlx::query_scalar("SELECT command_cooldowns FROM chats WHERE chat_id = $1 FOR UPDATE")
            .bind(chat_id)
            .fetch_optional(&mut *tx)
            .await?;
    let mut settings = stored.flatten().map(|j| j.0).unwrap_or_default();
    mutate(&mut settings);
    let payload = (!settings.is_empty()).then(|| Json(settings.clone()));
    let res = sqlx::query(
        "UPDATE chats SET command_cooldowns = $2, updated_at = NOW() WHERE chat_id = $1",
    )
    .bind(chat_id)
    .bind(payload)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Err(crate::error::AppError::Other(anyhow::anyhow!(
            "chat {chat_id} not found while updating command_cooldowns"
        )));
    }
    tx.commit().await?;
    Ok(settings)
}
