use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

use crate::error::AppResult;

#[derive(Debug, Clone, FromRow)]
pub struct NofuckRow {
    pub chat_id: i64,
    pub user_id: i64,
    pub active: bool,
    pub started_at: Option<DateTime<Utc>>,
    pub best_secs: i64,
    pub attempts: i32,
    pub violations: i32,
}

#[derive(Debug, Clone, FromRow)]
pub struct NofuckLeaderboardEntry {
    pub user_id: i64,
    pub active: bool,
    pub started_at: Option<DateTime<Utc>>,
    pub best_secs: i64,
    pub attempts: i32,
    pub username: Option<String>,
    pub first_name: String,
    pub last_name: Option<String>,
}

impl NofuckLeaderboardEntry {
    pub fn display_name(&self) -> String {
        let base = match &self.last_name {
            Some(l) if !l.trim().is_empty() => format!("{} {}", self.first_name, l),
            _ => self.first_name.clone(),
        };
        let clean = if !base.trim().is_empty() {
            base
        } else if let Some(u) = self.username.as_deref().filter(|u| !u.trim().is_empty()) {
            u.to_owned()
        } else {
            format!("id:{}", self.user_id)
        };
        clean.replace('@', "＠")
    }

    pub fn effective_best_secs(&self, now: DateTime<Utc>) -> i64 {
        let current = if self.active {
            self.started_at
                .map(|s| (now - s).num_seconds().max(0))
                .unwrap_or(0)
        } else {
            0
        };
        self.best_secs.max(current)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChallengeStartOutcome {
    Started { best_secs: i64, attempts: i32 },
    AlreadyActive { current_secs: i64, best_secs: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViolationOutcome {
    pub streak_secs: i64,
    pub best_secs: i64,
    pub is_new_record: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PardonOutcome {
    Restored {
        restored_secs: i64,
        rule_id: Option<String>,
    },
    AlreadyActive,
    Expired,
    NothingToPardon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopChallengeOutcome {
    Stopped { streak_secs: i64, best_secs: i64 },
    NotActive,
}

const MAX_PARDON_WINDOW_SECS: i64 = 48 * 3600;

pub async fn start_or_status(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    now: DateTime<Utc>,
) -> AppResult<ChallengeStartOutcome> {
    let mut tx = pool.begin().await?;

    let existing = sqlx::query_as::<_, NofuckRow>(
        r#"
        SELECT chat_id, user_id, active, started_at, best_secs, attempts, violations
        FROM nofuck_challenges
        WHERE chat_id = $1 AND user_id = $2
        FOR UPDATE
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(row) = existing {
        if row.active {
            let current_secs = row
                .started_at
                .map(|s| (now - s).num_seconds().max(0))
                .unwrap_or(0);
            let best_secs = row.best_secs.max(current_secs);
            tx.rollback().await?;
            return Ok(ChallengeStartOutcome::AlreadyActive {
                current_secs,
                best_secs,
            });
        }
        let attempts = row.attempts + 1;
        sqlx::query(
            r#"
            UPDATE nofuck_challenges
            SET active = TRUE, started_at = $3, attempts = $4, updated_at = $3
            WHERE chat_id = $1 AND user_id = $2
            "#,
        )
        .bind(chat_id)
        .bind(user_id)
        .bind(now)
        .bind(attempts)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(ChallengeStartOutcome::Started {
            best_secs: row.best_secs,
            attempts,
        });
    }

    sqlx::query(
        r#"
        INSERT INTO nofuck_challenges (chat_id, user_id, active, started_at, best_secs, attempts, violations, updated_at)
        VALUES ($1, $2, TRUE, $3, 0, 1, 0, $3)
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(ChallengeStartOutcome::Started {
        best_secs: 0,
        attempts: 1,
    })
}

pub async fn stop_challenge(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    now: DateTime<Utc>,
) -> AppResult<StopChallengeOutcome> {
    let mut tx = pool.begin().await?;
    let existing = sqlx::query_as::<_, NofuckRow>(
        r#"
        SELECT chat_id, user_id, active, started_at, best_secs, attempts, violations
        FROM nofuck_challenges
        WHERE chat_id = $1 AND user_id = $2
        FOR UPDATE
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(row) = existing.filter(|r| r.active) else {
        tx.rollback().await?;
        return Ok(StopChallengeOutcome::NotActive);
    };
    let streak_secs = row
        .started_at
        .map(|s| (now - s).num_seconds().max(0))
        .unwrap_or(0);
    let best_secs = row.best_secs.max(streak_secs);
    sqlx::query(
        r#"
        UPDATE nofuck_challenges
        SET active = FALSE, started_at = NULL, best_secs = $3, updated_at = $4
        WHERE chat_id = $1 AND user_id = $2
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(best_secs)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StopChallengeOutcome::Stopped {
        streak_secs,
        best_secs,
    })
}

/// Toggle hardcore mode for a chat: an edit made during a streak counts even for a message
/// sent before the streak started. Returns the new state.
pub async fn toggle_hardcore(pool: &PgPool, chat_id: i64) -> AppResult<bool> {
    let enabled = sqlx::query_scalar::<_, bool>(
        r#"
        UPDATE chats
        SET nofuck_hardcore = NOT nofuck_hardcore, updated_at = NOW()
        WHERE chat_id = $1
        RETURNING nofuck_hardcore
        "#,
    )
    .bind(chat_id)
    .fetch_one(pool)
    .await?;
    Ok(enabled)
}

pub async fn record_violation(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    sent_at: DateTime<Utc>,
    edited_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    rule_id: Option<&str>,
) -> AppResult<Option<ViolationOutcome>> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query_as::<_, NofuckRow>(
        r#"
        SELECT chat_id, user_id, active, started_at, best_secs, attempts, violations
        FROM nofuck_challenges
        WHERE chat_id = $1 AND user_id = $2
        FOR UPDATE
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    // Telegram timestamps have second precision. Edits keep the original send time.
    let before_start = |at: DateTime<Utc>| {
        row.started_at
            .is_some_and(|start| at.timestamp() < start.timestamp())
    };
    let mut counts = row.active && !before_start(sent_at);
    // In hardcore mode an edit made during the streak counts even for an older message.
    if row.active && !counts && edited_at.is_some_and(|edit| !before_start(edit)) {
        counts =
            sqlx::query_scalar::<_, bool>("SELECT nofuck_hardcore FROM chats WHERE chat_id = $1")
                .bind(chat_id)
                .fetch_optional(&mut *tx)
                .await?
                .unwrap_or(false);
    }
    if !counts {
        tx.rollback().await?;
        return Ok(None);
    }

    let streak_secs = row
        .started_at
        .map(|s| (now - s).num_seconds().max(0))
        .unwrap_or(0);
    let is_new_record = streak_secs > row.best_secs;
    let best_secs = row.best_secs.max(streak_secs);

    sqlx::query(
        r#"
        UPDATE nofuck_challenges
        SET active = FALSE,
            started_at = NULL,
            best_secs = $3,
            violations = violations + 1,
            last_broken_started_at = $5,
            last_broken_best_secs = $6,
            last_broken_at = $4,
            last_broken_rule_id = $7,
            updated_at = $4
        WHERE chat_id = $1 AND user_id = $2
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(best_secs)
    .bind(now)
    .bind(row.started_at)
    .bind(row.best_secs)
    .bind(rule_id)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(ViolationOutcome {
        streak_secs,
        best_secs,
        is_new_record,
    }))
}

#[derive(FromRow)]
struct PardonRow {
    active: bool,
    last_broken_started_at: Option<DateTime<Utc>>,
    last_broken_best_secs: Option<i64>,
    last_broken_at: Option<DateTime<Utc>>,
    last_broken_rule_id: Option<String>,
}

/// Admin pardon: restore a user's mistakenly broken «Без мата» streak to its pre-violation start
/// time and best record within the 48-hour pardon window, decrementing the violation counter once.
pub async fn pardon_last_violation(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    now: DateTime<Utc>,
) -> AppResult<PardonOutcome> {
    let mut tx = pool.begin().await?;
    let row = sqlx::query_as::<_, PardonRow>(
        r#"
        SELECT active, last_broken_started_at, last_broken_best_secs, last_broken_at, last_broken_rule_id
        FROM nofuck_challenges
        WHERE chat_id = $1 AND user_id = $2
        FOR UPDATE
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(row) = row else {
        tx.rollback().await?;
        return Ok(PardonOutcome::NothingToPardon);
    };
    if row.active {
        tx.rollback().await?;
        return Ok(PardonOutcome::AlreadyActive);
    }
    let Some(prev_start) = row.last_broken_started_at else {
        tx.rollback().await?;
        return Ok(PardonOutcome::NothingToPardon);
    };
    if let Some(broken_at) = row.last_broken_at
        && (now - broken_at).num_seconds() > MAX_PARDON_WINDOW_SECS
    {
        tx.rollback().await?;
        return Ok(PardonOutcome::Expired);
    }
    let prev_best = row.last_broken_best_secs.unwrap_or(0).max(0);
    sqlx::query(
        r#"
        UPDATE nofuck_challenges
        SET active = TRUE,
            started_at = $3,
            best_secs = $4,
            violations = GREATEST(violations - 1, 0),
            last_broken_started_at = NULL,
            last_broken_best_secs = NULL,
            last_broken_at = NULL,
            last_broken_rule_id = NULL,
            updated_at = $5
        WHERE chat_id = $1 AND user_id = $2
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(prev_start)
    .bind(prev_best)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    Ok(PardonOutcome::Restored {
        restored_secs: (now - prev_start).num_seconds().max(0),
        rule_id: row.last_broken_rule_id,
    })
}

pub async fn get_leaderboard(
    pool: &PgPool,
    chat_id: i64,
    limit: i64,
) -> AppResult<Vec<NofuckLeaderboardEntry>> {
    let rows = sqlx::query_as::<_, NofuckLeaderboardEntry>(
        r#"
        SELECT c.user_id, c.active, c.started_at, c.best_secs, c.attempts,
               u.username, u.first_name, u.last_name
        FROM nofuck_challenges c
        JOIN users u ON u.user_id = c.user_id
        WHERE c.chat_id = $1
        ORDER BY
            GREATEST(
                c.best_secs,
                CASE
                    WHEN c.active THEN GREATEST(EXTRACT(EPOCH FROM (NOW() - c.started_at))::BIGINT, 0)
                    ELSE 0
                END
            ) DESC,
            c.active DESC,
            c.user_id ASC
        LIMIT $2
        "#,
    )
    .bind(chat_id)
    .bind(limit.clamp(1, 100))
    .fetch_all(pool)
    .await?;

    Ok(rows)
}

pub async fn load_active_participants(pool: &PgPool) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        r#"
        SELECT c.chat_id, c.user_id
        FROM nofuck_challenges c
        LEFT JOIN chats ch USING (chat_id)
        WHERE c.active AND (ch.bot_status IS NULL OR ch.bot_status NOT IN ('left', 'kicked'))
        "#,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn load_active_participants_for_chat(
    pool: &PgPool,
    chat_id: i64,
) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT chat_id, user_id FROM nofuck_challenges WHERE chat_id = $1 AND active",
    )
    .bind(chat_id)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
