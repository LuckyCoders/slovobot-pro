use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

use crate::db::archive::{EditedMessage, NewMessage};
use crate::error::AppResult;
use crate::features::text::extract_text_stats;

#[derive(Debug, Clone, Default)]
pub struct CounterIncrement {
    pub word_count: i64,
    pub char_count: i64,
    pub emoji_count: i64,
    pub is_command: bool,
    pub media_type: String,
    pub is_reply: bool,
    pub is_forward: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct WordCount {
    pub word: String,
    pub cnt: i64,
}

#[derive(Debug, Clone)]
pub struct ChatStatSummary {
    pub title: String,
    pub total_messages: i64,
    pub stickers: i64,
    pub gifs: i64,
    pub videos: i64,
    pub photos: i64,
    pub voices: i64,
    pub files: i64,
    pub activity_rank: i64,
    pub tracking_days: i64,
}

#[derive(Debug, Clone)]
pub struct UserChatStatSummary {
    pub user_messages: i64,
    pub chat_messages: i64,
    pub stickers: i64,
    pub chat_stickers: i64,
    pub photos: i64,
    pub chat_photos: i64,
    pub gifs: i64,
    pub chat_gifs: i64,
    pub videos: i64,
    pub chat_videos: i64,
    pub voices: i64,
    pub chat_voices: i64,
    pub files: i64,
    pub chat_files: i64,
    pub commands: i64,
    pub chat_commands: i64,
    pub lexicon_size: i64,
    pub top_words: Vec<WordCount>,
}

#[derive(Debug, Clone)]
pub struct UserGlobalStatSummary {
    pub total_messages: i64,
    pub total_words: i64,
    pub total_emojis: i64,
    pub lexicon_size: i64,
    pub common_chats: i64,
    pub top_words: Vec<WordCount>,
}

/// Atomically archives a message and updates analytics counters + word stats in a single
/// round-trip multi-CTE under `SET LOCAL synchronous_commit = off`.
/// Returns `true` if the message was newly inserted, `false` on redelivery duplicate.
pub async fn ingest_message_and_analytics(
    pool: &PgPool,
    msg: &NewMessage<'_>,
    user_id_for_stats: Option<i64>,
    inc: &CounterIncrement,
    tokens: &BTreeMap<String, i64>,
) -> AppResult<bool> {
    let photo = i64::from(inc.media_type == "photo");
    let video = i64::from(inc.media_type == "video");
    let voice = i64::from(inc.media_type == "voice");
    let video_note = i64::from(inc.media_type == "video_note");
    let sticker = i64::from(inc.media_type == "sticker");
    let gif = i64::from(inc.media_type == "animation");
    let doc = i64::from(inc.media_type == "document" || inc.media_type == "audio");
    let cmd = i64::from(inc.is_command);
    let reply = i64::from(inc.is_reply);
    let forward = i64::from(inc.is_forward);

    // BTreeMap guarantees sorted key order across all concurrent transactions -> prevents PG 40P01 deadlocks.
    let words: Vec<&str> = tokens.keys().map(String::as_str).collect();
    let counts: Vec<i64> = tokens.values().copied().collect();

    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL synchronous_commit = off")
        .execute(&mut *tx)
        .await?;

    let inserted = sqlx::query_scalar::<_, bool>(
        r#"
        WITH ins AS (
            INSERT INTO messages (
                chat_id, message_id, message_thread_id, user_id, sender_chat_id,
                sender_name_cache, reply_to_message_id, forward_origin, text,
                entities, media_type, file_id, file_unique_id, media_group_id,
                special_payload, is_topic_message, created_at, analytics_counted
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $32, $33, $14, $15, $16::BIGINT IS NOT NULL)
            ON CONFLICT (chat_id, message_id) DO UPDATE SET
                message_thread_id = EXCLUDED.message_thread_id, user_id = EXCLUDED.user_id,
                sender_chat_id = EXCLUDED.sender_chat_id, sender_name_cache = EXCLUDED.sender_name_cache,
                reply_to_message_id = EXCLUDED.reply_to_message_id, forward_origin = EXCLUDED.forward_origin,
                text = EXCLUDED.text, entities = EXCLUDED.entities, media_type = EXCLUDED.media_type,
                file_id = EXCLUDED.file_id, file_unique_id = EXCLUDED.file_unique_id,
                media_group_id = EXCLUDED.media_group_id, special_payload = EXCLUDED.special_payload,
                is_topic_message = EXCLUDED.is_topic_message, created_at = EXCLUDED.created_at,
                edited_at = NULL, migrated_history = FALSE,
                analytics_counted = EXCLUDED.analytics_counted
            WHERE messages.migrated_history
            RETURNING 1
        ),
        ucc AS (
            INSERT INTO user_chat_counters (
                chat_id, user_id, msg_count, word_count, char_count, emoji_count, command_count,
                photo_count, video_count, voice_count, video_note_count, sticker_count, gif_count,
                doc_count, reply_count, forward_count, last_msg_at
            )
            SELECT
                $1, $16, 1, $17, $18, $19, $20,
                $21, $22, $23, $24, $25, $26,
                $27, $28, $29, $15
            WHERE EXISTS (SELECT 1 FROM ins) AND $16::BIGINT IS NOT NULL
            ON CONFLICT (chat_id, user_id) DO UPDATE SET
                msg_count = user_chat_counters.msg_count + 1,
                word_count = user_chat_counters.word_count + EXCLUDED.word_count,
                char_count = user_chat_counters.char_count + EXCLUDED.char_count,
                emoji_count = user_chat_counters.emoji_count + EXCLUDED.emoji_count,
                command_count = user_chat_counters.command_count + EXCLUDED.command_count,
                photo_count = user_chat_counters.photo_count + EXCLUDED.photo_count,
                video_count = user_chat_counters.video_count + EXCLUDED.video_count,
                voice_count = user_chat_counters.voice_count + EXCLUDED.voice_count,
                video_note_count = user_chat_counters.video_note_count + EXCLUDED.video_note_count,
                sticker_count = user_chat_counters.sticker_count + EXCLUDED.sticker_count,
                gif_count = user_chat_counters.gif_count + EXCLUDED.gif_count,
                doc_count = user_chat_counters.doc_count + EXCLUDED.doc_count,
                reply_count = user_chat_counters.reply_count + EXCLUDED.reply_count,
                forward_count = user_chat_counters.forward_count + EXCLUDED.forward_count,
                last_msg_at = GREATEST(user_chat_counters.last_msg_at, EXCLUDED.last_msg_at)
        ),
        ws AS (
            INSERT INTO word_stats (chat_id, user_id, word, cnt, last_used_at)
            SELECT $1, $16, t.w, t.c, $15
            FROM UNNEST($30::text[], $31::bigint[]) AS t(w, c)
            WHERE EXISTS (SELECT 1 FROM ins) AND $16::BIGINT IS NOT NULL
            ORDER BY t.w
            ON CONFLICT (chat_id, user_id, word) DO UPDATE SET
                cnt = word_stats.cnt + EXCLUDED.cnt,
                last_used_at = GREATEST(word_stats.last_used_at, EXCLUDED.last_used_at)
        ),
        cws AS (
            INSERT INTO chat_word_stats (chat_id, word, cnt)
            SELECT $1, t.w, t.c
            FROM UNNEST($30::text[], $31::bigint[]) AS t(w, c)
            WHERE EXISTS (SELECT 1 FROM ins) AND $16::BIGINT IS NOT NULL
            ORDER BY t.w
            ON CONFLICT (chat_id, word) DO UPDATE SET
                cnt = chat_word_stats.cnt + EXCLUDED.cnt
        ),
        uws AS (
            INSERT INTO user_word_stats (user_id, word, cnt)
            SELECT $16, t.w, t.c
            FROM UNNEST($30::text[], $31::bigint[]) AS t(w, c)
            WHERE EXISTS (SELECT 1 FROM ins) AND $16::BIGINT IS NOT NULL
            ORDER BY t.w
            ON CONFLICT (user_id, word) DO UPDATE SET
                cnt = user_word_stats.cnt + EXCLUDED.cnt
        )
        SELECT EXISTS (SELECT 1 FROM ins)
        "#,
    )
    .bind(msg.chat_id)
    .bind(msg.message_id)
    .bind(msg.message_thread_id)
    .bind(msg.user_id)
    .bind(msg.sender_chat_id)
    .bind(msg.sender_name_cache)
    .bind(msg.reply_to_message_id)
    .bind(&msg.forward_origin)
    .bind(msg.text)
    .bind(&msg.entities)
    .bind(msg.media_type)
    .bind(msg.file_id)
    .bind(msg.file_unique_id)
    .bind(msg.is_topic_message)
    .bind(msg.created_at)
    .bind(user_id_for_stats)
    .bind(inc.word_count)
    .bind(inc.char_count)
    .bind(inc.emoji_count)
    .bind(cmd)
    .bind(photo)
    .bind(video)
    .bind(voice)
    .bind(video_note)
    .bind(sticker)
    .bind(gif)
    .bind(doc)
    .bind(reply)
    .bind(forward)
    .bind(&words)
    .bind(&counts)
    .bind(msg.media_group_id)
    .bind(&msg.special_payload)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(inserted)
}

#[derive(FromRow)]
struct PrevMessageForEdit {
    user_id: Option<i64>,
    forward_origin: Option<serde_json::Value>,
    text: Option<String>,
    edited_at: Option<DateTime<Utc>>,
    migrated_history: bool,
    analytics_counted: bool,
}

/// Atomically updates an archived message on `edited_message` and reconciles
/// word frequencies and text counters to reflect the latest text without double-counting.
pub async fn apply_edited_message_and_analytics(
    pool: &PgPool,
    edit: &EditedMessage<'_>,
    user_id_for_stats: Option<i64>,
    min_word_len: usize,
) -> AppResult<()> {
    let msg = &edit.message;
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL synchronous_commit = off")
        .execute(&mut *tx)
        .await?;

    let prev = sqlx::query_as::<_, PrevMessageForEdit>(
        r#"
        SELECT user_id, forward_origin, text, edited_at, migrated_history, analytics_counted
        FROM messages
        WHERE chat_id = $1 AND message_id = $2
        FOR UPDATE
        "#,
    )
    .bind(msg.chat_id)
    .bind(msg.message_id)
    .fetch_optional(&mut *tx)
    .await?;

    let Some(prev) = prev else {
        // Edit arrived for an unarchived message: archive it without inventing counter increments.
        sqlx::query(
            r#"
            INSERT INTO messages (
                chat_id, message_id, message_thread_id, user_id, sender_chat_id,
                sender_name_cache, reply_to_message_id, forward_origin, text,
                entities, media_type, file_id, file_unique_id, media_group_id,
                special_payload, is_topic_message, created_at, edited_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)
            ON CONFLICT (chat_id, message_id) DO NOTHING
            "#,
        )
        .bind(msg.chat_id)
        .bind(msg.message_id)
        .bind(msg.message_thread_id)
        .bind(msg.user_id)
        .bind(msg.sender_chat_id)
        .bind(msg.sender_name_cache)
        .bind(msg.reply_to_message_id)
        .bind(&msg.forward_origin)
        .bind(msg.text)
        .bind(&msg.entities)
        .bind(msg.media_type)
        .bind(msg.file_id)
        .bind(msg.file_unique_id)
        .bind(msg.media_group_id)
        .bind(&msg.special_payload)
        .bind(msg.is_topic_message)
        .bind(msg.created_at)
        .bind(edit.edited_at)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(());
    };

    if !prev.migrated_history && prev.edited_at.is_some_and(|e| e > edit.edited_at) {
        tx.commit().await?;
        return Ok(());
    }

    sqlx::query(
        r#"
        UPDATE messages SET
            text = $3,
            entities = $4,
            media_type = $5,
            file_id = $6,
            file_unique_id = $7,
            special_payload = $8,
            message_thread_id = CASE WHEN migrated_history THEN $9 ELSE message_thread_id END,
            user_id = CASE WHEN migrated_history THEN $10 ELSE user_id END,
            sender_chat_id = CASE WHEN migrated_history THEN $11 ELSE sender_chat_id END,
            sender_name_cache = CASE WHEN migrated_history THEN $12 ELSE sender_name_cache END,
            reply_to_message_id = CASE WHEN migrated_history THEN $13 ELSE reply_to_message_id END,
            forward_origin = CASE WHEN migrated_history THEN $14 ELSE forward_origin END,
            media_group_id = CASE WHEN migrated_history THEN $15 ELSE media_group_id END,
            is_topic_message = CASE WHEN migrated_history THEN $16 ELSE is_topic_message END,
            created_at = CASE WHEN migrated_history THEN $17 ELSE created_at END,
            edited_at = $18,
            analytics_counted = CASE WHEN migrated_history THEN FALSE ELSE analytics_counted END,
            migrated_history = FALSE
        WHERE chat_id = $1 AND message_id = $2
        "#,
    )
    .bind(msg.chat_id)
    .bind(msg.message_id)
    .bind(msg.text)
    .bind(&msg.entities)
    .bind(msg.media_type)
    .bind(msg.file_id)
    .bind(msg.file_unique_id)
    .bind(&msg.special_payload)
    .bind(msg.message_thread_id)
    .bind(msg.user_id)
    .bind(msg.sender_chat_id)
    .bind(msg.sender_name_cache)
    .bind(msg.reply_to_message_id)
    .bind(&msg.forward_origin)
    .bind(msg.media_group_id)
    .bind(msg.is_topic_message)
    .bind(msg.created_at)
    .bind(edit.edited_at)
    .execute(&mut *tx)
    .await?;

    // Reconcile analytics only for counted non-forwarded group messages from non-bot users.
    if prev.analytics_counted
        && !prev.migrated_history
        && msg.chat_id < 0
        && prev.forward_origin.is_none()
        && msg.forward_origin.is_none()
        && let Some(uid) = user_id_for_stats.filter(|uid| prev.user_id.is_none_or(|p| p == *uid))
    {
        let (old_tokens, old_wc, old_chars, old_emojis, old_cmd) =
            extract_text_stats(prev.text.as_deref(), min_word_len);
        let (new_tokens, new_wc, new_chars, new_emojis, new_cmd) =
            extract_text_stats(msg.text, min_word_len);

        let d_wc = new_wc - old_wc;
        let d_chars = new_chars - old_chars;
        let d_emojis = new_emojis - old_emojis;
        let d_cmd = i64::from(new_cmd) - i64::from(old_cmd);

        if d_wc != 0 || d_chars != 0 || d_emojis != 0 || d_cmd != 0 {
            sqlx::query(
                r#"
                UPDATE user_chat_counters
                SET word_count = GREATEST(0, word_count + $3),
                    char_count = GREATEST(0, char_count + $4),
                    emoji_count = GREATEST(0, emoji_count + $5),
                    command_count = GREATEST(0, command_count + $6)
                WHERE chat_id = $1 AND user_id = $2
                "#,
            )
            .bind(msg.chat_id)
            .bind(uid)
            .bind(d_wc)
            .bind(d_chars)
            .bind(d_emojis)
            .bind(d_cmd)
            .execute(&mut *tx)
            .await?;
        }

        let mut deltas: BTreeMap<&str, i64> = BTreeMap::new();
        for (w, &c) in &old_tokens {
            *deltas.entry(w.as_str()).or_insert(0) -= c;
        }
        for (w, &c) in &new_tokens {
            *deltas.entry(w.as_str()).or_insert(0) += c;
        }

        let mut delta_words = Vec::new();
        let mut delta_counts = Vec::new();
        for (w, delta) in deltas {
            if delta != 0 {
                delta_words.push(w);
                delta_counts.push(delta);
            }
        }

        // Apply all positive & negative deltas in strict ascending (table, word) order matching
        // `ingest_message_and_analytics` (`word_stats` -> `chat_word_stats` -> `user_word_stats`)
        // to eliminate PostgreSQL 40P01 deadlocks between concurrent edits and ingests.
        if !delta_words.is_empty() {
            sqlx::query(
                r#"
                MERGE INTO word_stats AS ws
                USING (
                    SELECT t.w, t.d
                    FROM UNNEST($4::text[], $5::bigint[]) AS t(w, d)
                    ORDER BY t.w
                ) AS src
                ON ws.chat_id = $1 AND ws.user_id = $2 AND ws.word = src.w
                WHEN MATCHED AND ws.cnt + src.d <= 0 THEN
                    DELETE
                WHEN MATCHED THEN
                    UPDATE SET
                        cnt = ws.cnt + src.d,
                        last_used_at = CASE
                            WHEN src.d > 0 THEN GREATEST(ws.last_used_at, $3)
                            ELSE ws.last_used_at
                        END
                WHEN NOT MATCHED AND src.d > 0 THEN
                    INSERT (chat_id, user_id, word, cnt, last_used_at)
                    VALUES ($1, $2, src.w, src.d, $3)
                "#,
            )
            .bind(msg.chat_id)
            .bind(uid)
            .bind(edit.edited_at)
            .bind(&delta_words)
            .bind(&delta_counts)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                MERGE INTO chat_word_stats AS cws
                USING (
                    SELECT t.w, t.d
                    FROM UNNEST($2::text[], $3::bigint[]) AS t(w, d)
                    ORDER BY t.w
                ) AS src
                ON cws.chat_id = $1 AND cws.word = src.w
                WHEN MATCHED AND cws.cnt + src.d <= 0 THEN
                    DELETE
                WHEN MATCHED THEN
                    UPDATE SET cnt = cws.cnt + src.d
                WHEN NOT MATCHED AND src.d > 0 THEN
                    INSERT (chat_id, word, cnt)
                    VALUES ($1, src.w, src.d)
                "#,
            )
            .bind(msg.chat_id)
            .bind(&delta_words)
            .bind(&delta_counts)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                MERGE INTO user_word_stats AS uws
                USING (
                    SELECT t.w, t.d
                    FROM UNNEST($2::text[], $3::bigint[]) AS t(w, d)
                    ORDER BY t.w
                ) AS src
                ON uws.user_id = $1 AND uws.word = src.w
                WHEN MATCHED AND uws.cnt + src.d <= 0 THEN
                    DELETE
                WHEN MATCHED THEN
                    UPDATE SET cnt = uws.cnt + src.d
                WHEN NOT MATCHED AND src.d > 0 THEN
                    INSERT (user_id, word, cnt)
                    VALUES ($1, src.w, src.d)
                "#,
            )
            .bind(uid)
            .bind(&delta_words)
            .bind(&delta_counts)
            .execute(&mut *tx)
            .await?;
        }
    }

    tx.commit().await?;
    Ok(())
}

const WORD_STATS_BACKFILL_TASK: &str = "word_stats_v1_1_1_backfill";
const WORD_STATS_BACKFILL_LOCK: i64 = 0x534C_4F56_4F57_5331;

#[derive(FromRow)]
struct ArchiveAnalyticsRow {
    chat_id: i64,
    message_id: i32,
    user_id: i64,
    text: Option<String>,
    media_type: String,
    reply_to_message_id: Option<i32>,
    created_at: DateTime<Utc>,
}

#[derive(Default)]
struct CounterTotals {
    msg_count: i64,
    word_count: i64,
    char_count: i64,
    emoji_count: i64,
    command_count: i64,
    photo_count: i64,
    video_count: i64,
    voice_count: i64,
    video_note_count: i64,
    sticker_count: i64,
    gif_count: i64,
    doc_count: i64,
    reply_count: i64,
    last_msg_at: Option<DateTime<Utc>>,
}

/// Runs a one-time idempotent startup rebuild of word tables and group counters from `messages`
/// so pre-v1.1.1 DM messages and forwards are removed from `/me` and `/top`.
pub async fn backfill_word_stats_if_needed(pool: &PgPool, min_word_len: usize) -> AppResult<bool> {
    let already_done = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM schema_maintenance WHERE task_name = $1)",
    )
    .bind(WORD_STATS_BACKFILL_TASK)
    .fetch_one(pool)
    .await?;
    if already_done {
        return Ok(false);
    }
    Ok(rebuild_word_stats_internal(pool, min_word_len, true)
        .await?
        .is_some())
}

/// Deterministically rebuilds `word_stats`, `chat_word_stats`, `user_word_stats`, and
/// `user_chat_counters` from non-forwarded group messages in `messages` (and strips DM rows).
pub async fn rebuild_word_stats_from_archive(
    pool: &PgPool,
    min_word_len: usize,
) -> AppResult<usize> {
    Ok(rebuild_word_stats_internal(pool, min_word_len, false)
        .await?
        .unwrap_or(0))
}

async fn rebuild_word_stats_internal(
    pool: &PgPool,
    min_word_len: usize,
    only_if_needed: bool,
) -> AppResult<Option<usize>> {
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(WORD_STATS_BACKFILL_LOCK)
        .execute(&mut *tx)
        .await?;

    if only_if_needed {
        let already_done = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM schema_maintenance WHERE task_name = $1)",
        )
        .bind(WORD_STATS_BACKFILL_TASK)
        .fetch_one(&mut *tx)
        .await?;
        if already_done {
            tx.commit().await?;
            return Ok(None);
        }
    }

    sqlx::query(
        r#"
        UPDATE messages m
        SET analytics_counted = (
            m.chat_id < 0
            AND m.forward_origin IS NULL
            AND m.user_id IS NOT NULL
            AND NOT m.migrated_history
            AND NOT EXISTS (
                SELECT 1 FROM users u WHERE u.user_id = m.user_id AND u.is_bot = TRUE
            )
        )
        "#,
    )
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM word_stats")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM chat_word_stats")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM user_word_stats")
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM user_chat_counters")
        .execute(&mut *tx)
        .await?;

    // Stream archive in bounded keyset pages so raw message text never accumulates in RAM.
    const PAGE_SIZE: i64 = 5000;
    let mut processed: usize = 0;
    let mut cursor: Option<(i64, i32)> = None;
    let mut counters: BTreeMap<(i64, i64), CounterTotals> = BTreeMap::new();
    let mut word_stats: BTreeMap<(i64, i64, String), (i64, DateTime<Utc>)> = BTreeMap::new();
    let mut chat_words: BTreeMap<(i64, String), i64> = BTreeMap::new();
    let mut user_words: BTreeMap<(i64, String), i64> = BTreeMap::new();

    loop {
        let rows = if let Some((last_chat, last_msg)) = cursor {
            sqlx::query_as::<_, ArchiveAnalyticsRow>(
                r#"
                SELECT m.chat_id, m.message_id, m.user_id, m.text, m.media_type,
                       m.reply_to_message_id, m.created_at
                FROM messages m
                WHERE m.analytics_counted = TRUE
                  AND m.user_id IS NOT NULL
                  AND (m.chat_id, m.message_id) > ($1, $2)
                ORDER BY m.chat_id, m.message_id
                LIMIT $3
                "#,
            )
            .bind(last_chat)
            .bind(last_msg)
            .bind(PAGE_SIZE)
            .fetch_all(&mut *tx)
            .await?
        } else {
            sqlx::query_as::<_, ArchiveAnalyticsRow>(
                r#"
                SELECT m.chat_id, m.message_id, m.user_id, m.text, m.media_type,
                       m.reply_to_message_id, m.created_at
                FROM messages m
                WHERE m.analytics_counted = TRUE
                  AND m.user_id IS NOT NULL
                ORDER BY m.chat_id, m.message_id
                LIMIT $1
                "#,
            )
            .bind(PAGE_SIZE)
            .fetch_all(&mut *tx)
            .await?
        };

        if rows.is_empty() {
            break;
        }
        let batch_len = rows.len();
        processed += batch_len;
        if let Some(last) = rows.last() {
            cursor = Some((last.chat_id, last.message_id));
        }

        for row in rows {
            let (tokens, wc, chars, emojis, is_cmd) =
                extract_text_stats(row.text.as_deref(), min_word_len);
            let entry = counters.entry((row.chat_id, row.user_id)).or_default();
            entry.msg_count += 1;
            entry.word_count += wc;
            entry.char_count += chars;
            entry.emoji_count += emojis;
            entry.command_count += i64::from(is_cmd);
            entry.photo_count += i64::from(row.media_type == "photo");
            entry.video_count += i64::from(row.media_type == "video");
            entry.voice_count += i64::from(row.media_type == "voice");
            entry.video_note_count += i64::from(row.media_type == "video_note");
            entry.sticker_count += i64::from(row.media_type == "sticker");
            entry.gif_count += i64::from(row.media_type == "animation");
            entry.doc_count += i64::from(row.media_type == "document" || row.media_type == "audio");
            entry.reply_count += i64::from(row.reply_to_message_id.is_some());
            entry.last_msg_at = Some(
                entry
                    .last_msg_at
                    .map_or(row.created_at, |prev| prev.max(row.created_at)),
            );

            for (word, cnt) in tokens {
                let ws_entry = word_stats
                    .entry((row.chat_id, row.user_id, word.clone()))
                    .or_insert((0, row.created_at));
                ws_entry.0 += cnt;
                if row.created_at > ws_entry.1 {
                    ws_entry.1 = row.created_at;
                }
                *chat_words.entry((row.chat_id, word.clone())).or_insert(0) += cnt;
                *user_words.entry((row.user_id, word)).or_insert(0) += cnt;
            }
        }

        if (batch_len as i64) < PAGE_SIZE {
            break;
        }
    }

    if processed > 0 {
        const CHUNK: usize = 5000;
        let counter_items: Vec<_> = counters.into_iter().collect();
        for chunk in counter_items.chunks(CHUNK) {
            let chat_ids: Vec<i64> = chunk.iter().map(|((c, _), _)| *c).collect();
            let user_ids: Vec<i64> = chunk.iter().map(|((_, u), _)| *u).collect();
            let msgs: Vec<i64> = chunk.iter().map(|(_, t)| t.msg_count).collect();
            let words: Vec<i64> = chunk.iter().map(|(_, t)| t.word_count).collect();
            let chars: Vec<i64> = chunk.iter().map(|(_, t)| t.char_count).collect();
            let emojis: Vec<i64> = chunk.iter().map(|(_, t)| t.emoji_count).collect();
            let cmds: Vec<i64> = chunk.iter().map(|(_, t)| t.command_count).collect();
            let photos: Vec<i64> = chunk.iter().map(|(_, t)| t.photo_count).collect();
            let videos: Vec<i64> = chunk.iter().map(|(_, t)| t.video_count).collect();
            let voices: Vec<i64> = chunk.iter().map(|(_, t)| t.voice_count).collect();
            let vnotes: Vec<i64> = chunk.iter().map(|(_, t)| t.video_note_count).collect();
            let stickers: Vec<i64> = chunk.iter().map(|(_, t)| t.sticker_count).collect();
            let gifs: Vec<i64> = chunk.iter().map(|(_, t)| t.gif_count).collect();
            let docs: Vec<i64> = chunk.iter().map(|(_, t)| t.doc_count).collect();
            let replies: Vec<i64> = chunk.iter().map(|(_, t)| t.reply_count).collect();
            let last_at: Vec<Option<DateTime<Utc>>> =
                chunk.iter().map(|(_, t)| t.last_msg_at).collect();
            sqlx::query(
                r#"
                INSERT INTO user_chat_counters (
                    chat_id, user_id, msg_count, word_count, char_count, emoji_count, command_count,
                    photo_count, video_count, voice_count, video_note_count, sticker_count, gif_count,
                    doc_count, reply_count, forward_count, last_msg_at
                )
                SELECT c, u, m, w, ch, e, cmd, ph, v, vo, vn, st, g, d, r, 0, la
                FROM UNNEST(
                    $1::bigint[], $2::bigint[], $3::bigint[], $4::bigint[], $5::bigint[],
                    $6::bigint[], $7::bigint[], $8::bigint[], $9::bigint[], $10::bigint[],
                    $11::bigint[], $12::bigint[], $13::bigint[], $14::bigint[], $15::bigint[],
                    $16::timestamptz[]
                ) AS t(c, u, m, w, ch, e, cmd, ph, v, vo, vn, st, g, d, r, la)
                "#,
            )
            .bind(&chat_ids)
            .bind(&user_ids)
            .bind(&msgs)
            .bind(&words)
            .bind(&chars)
            .bind(&emojis)
            .bind(&cmds)
            .bind(&photos)
            .bind(&videos)
            .bind(&voices)
            .bind(&vnotes)
            .bind(&stickers)
            .bind(&gifs)
            .bind(&docs)
            .bind(&replies)
            .bind(&last_at)
            .execute(&mut *tx)
            .await?;
        }

        let ws_items: Vec<_> = word_stats.into_iter().collect();
        for chunk in ws_items.chunks(CHUNK) {
            let cids: Vec<i64> = chunk.iter().map(|((c, _, _), _)| *c).collect();
            let uids: Vec<i64> = chunk.iter().map(|((_, u, _), _)| *u).collect();
            let words: Vec<&str> = chunk.iter().map(|((_, _, w), _)| w.as_str()).collect();
            let cnts: Vec<i64> = chunk.iter().map(|(_, (cnt, _))| *cnt).collect();
            let used: Vec<DateTime<Utc>> = chunk.iter().map(|(_, (_, ts))| *ts).collect();
            sqlx::query(
                r#"
                INSERT INTO word_stats (chat_id, user_id, word, cnt, last_used_at)
                SELECT c, u, w, cnt, ts
                FROM UNNEST($1::bigint[], $2::bigint[], $3::text[], $4::bigint[], $5::timestamptz[])
                     AS t(c, u, w, cnt, ts)
                "#,
            )
            .bind(&cids)
            .bind(&uids)
            .bind(&words)
            .bind(&cnts)
            .bind(&used)
            .execute(&mut *tx)
            .await?;
        }

        let cws_items: Vec<_> = chat_words.into_iter().collect();
        for chunk in cws_items.chunks(CHUNK) {
            let cids: Vec<i64> = chunk.iter().map(|((c, _), _)| *c).collect();
            let words: Vec<&str> = chunk.iter().map(|((_, w), _)| w.as_str()).collect();
            let cnts: Vec<i64> = chunk.iter().map(|(_, cnt)| *cnt).collect();
            sqlx::query(
                r#"
                INSERT INTO chat_word_stats (chat_id, word, cnt)
                SELECT c, w, cnt
                FROM UNNEST($1::bigint[], $2::text[], $3::bigint[]) AS t(c, w, cnt)
                "#,
            )
            .bind(&cids)
            .bind(&words)
            .bind(&cnts)
            .execute(&mut *tx)
            .await?;
        }

        let uws_items: Vec<_> = user_words.into_iter().collect();
        for chunk in uws_items.chunks(CHUNK) {
            let uids: Vec<i64> = chunk.iter().map(|((u, _), _)| *u).collect();
            let words: Vec<&str> = chunk.iter().map(|((_, w), _)| w.as_str()).collect();
            let cnts: Vec<i64> = chunk.iter().map(|(_, cnt)| *cnt).collect();
            sqlx::query(
                r#"
                INSERT INTO user_word_stats (user_id, word, cnt)
                SELECT u, w, cnt
                FROM UNNEST($1::bigint[], $2::text[], $3::bigint[]) AS t(u, w, cnt)
                "#,
            )
            .bind(&uids)
            .bind(&words)
            .bind(&cnts)
            .execute(&mut *tx)
            .await?;
        }
    }

    sqlx::query(
        "INSERT INTO schema_maintenance (task_name) VALUES ($1) ON CONFLICT (task_name) DO NOTHING",
    )
    .bind(WORD_STATS_BACKFILL_TASK)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(Some(processed))
}

pub async fn record_message_analytics(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    inc: &CounterIncrement,
    tokens: &BTreeMap<String, i64>,
    msg_time: DateTime<Utc>,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;

    let photo = i64::from(inc.media_type == "photo");
    let video = i64::from(inc.media_type == "video");
    let voice = i64::from(inc.media_type == "voice");
    let video_note = i64::from(inc.media_type == "video_note");
    let sticker = i64::from(inc.media_type == "sticker");
    let gif = i64::from(inc.media_type == "animation");
    let doc = i64::from(inc.media_type == "document" || inc.media_type == "audio");
    let cmd = i64::from(inc.is_command);
    let reply = i64::from(inc.is_reply);
    let forward = i64::from(inc.is_forward);

    sqlx::query(
        r#"
        INSERT INTO user_chat_counters (
            chat_id, user_id, msg_count, word_count, char_count, emoji_count, command_count,
            photo_count, video_count, voice_count, video_note_count, sticker_count, gif_count,
            doc_count, reply_count, forward_count, last_msg_at
        )
        VALUES ($1, $2, 1, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
        ON CONFLICT (chat_id, user_id) DO UPDATE SET
            msg_count = user_chat_counters.msg_count + 1,
            word_count = user_chat_counters.word_count + EXCLUDED.word_count,
            char_count = user_chat_counters.char_count + EXCLUDED.char_count,
            emoji_count = user_chat_counters.emoji_count + EXCLUDED.emoji_count,
            command_count = user_chat_counters.command_count + EXCLUDED.command_count,
            photo_count = user_chat_counters.photo_count + EXCLUDED.photo_count,
            video_count = user_chat_counters.video_count + EXCLUDED.video_count,
            voice_count = user_chat_counters.voice_count + EXCLUDED.voice_count,
            video_note_count = user_chat_counters.video_note_count + EXCLUDED.video_note_count,
            sticker_count = user_chat_counters.sticker_count + EXCLUDED.sticker_count,
            gif_count = user_chat_counters.gif_count + EXCLUDED.gif_count,
            doc_count = user_chat_counters.doc_count + EXCLUDED.doc_count,
            reply_count = user_chat_counters.reply_count + EXCLUDED.reply_count,
            forward_count = user_chat_counters.forward_count + EXCLUDED.forward_count,
            last_msg_at = GREATEST(user_chat_counters.last_msg_at, EXCLUDED.last_msg_at)
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(inc.word_count)
    .bind(inc.char_count)
    .bind(inc.emoji_count)
    .bind(cmd)
    .bind(photo)
    .bind(video)
    .bind(voice)
    .bind(video_note)
    .bind(sticker)
    .bind(gif)
    .bind(doc)
    .bind(reply)
    .bind(forward)
    .bind(msg_time)
    .execute(&mut *tx)
    .await?;

    if !tokens.is_empty() {
        let words: Vec<&str> = tokens.keys().map(String::as_str).collect();
        let counts: Vec<i64> = tokens.values().copied().collect();

        sqlx::query(
            r#"
            WITH ws AS (
                INSERT INTO word_stats (chat_id, user_id, word, cnt, last_used_at)
                SELECT $1, $2, t.w, t.c, $5
                FROM UNNEST($3::text[], $4::bigint[]) AS t(w, c)
                ORDER BY t.w
                ON CONFLICT (chat_id, user_id, word) DO UPDATE SET
                    cnt = word_stats.cnt + EXCLUDED.cnt,
                    last_used_at = GREATEST(word_stats.last_used_at, EXCLUDED.last_used_at)
            ),
            cws AS (
                INSERT INTO chat_word_stats (chat_id, word, cnt)
                SELECT $1, t.w, t.c
                FROM UNNEST($3::text[], $4::bigint[]) AS t(w, c)
                ORDER BY t.w
                ON CONFLICT (chat_id, word) DO UPDATE SET
                    cnt = chat_word_stats.cnt + EXCLUDED.cnt
            ),
            uws AS (
                INSERT INTO user_word_stats (user_id, word, cnt)
                SELECT $2, t.w, t.c
                FROM UNNEST($3::text[], $4::bigint[]) AS t(w, c)
                ORDER BY t.w
                ON CONFLICT (user_id, word) DO UPDATE SET
                    cnt = user_word_stats.cnt + EXCLUDED.cnt
            )
            SELECT 1
            "#,
        )
        .bind(chat_id)
        .bind(user_id)
        .bind(&words)
        .bind(&counts)
        .bind(msg_time)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(())
}

#[derive(FromRow)]
struct ChatCombinedRow {
    title: String,
    msgs: i64,
    stickers: i64,
    gifs: i64,
    videos: i64,
    photos: i64,
    voices: i64,
    files: i64,
    first_seen: Option<DateTime<Utc>>,
}

pub async fn get_chat_activity_rank(pool: &PgPool, chat_id: i64) -> AppResult<i64> {
    let rank = sqlx::query_scalar::<_, i64>(
        r#"
        WITH ranked AS (
            SELECT chat_id, RANK() OVER (ORDER BY SUM(msg_count) DESC)::BIGINT AS rnk
            FROM user_chat_counters
            WHERE chat_id < 0
            GROUP BY chat_id
        )
        SELECT COALESCE((SELECT rnk FROM ranked WHERE chat_id = $1), 1)
        "#,
    )
    .bind(chat_id)
    .fetch_one(pool)
    .await?;
    Ok(rank)
}

pub async fn get_chat_stats(pool: &PgPool, chat_id: i64) -> AppResult<ChatStatSummary> {
    get_chat_stats_with_rank(pool, chat_id, None).await
}

pub async fn get_chat_stats_with_rank(
    pool: &PgPool,
    chat_id: i64,
    precomputed_rank: Option<i64>,
) -> AppResult<ChatStatSummary> {
    let combined_fut = sqlx::query_as::<_, ChatCombinedRow>(
        r#"
        SELECT
            COALESCE((SELECT title FROM chats WHERE chat_id = $1), 'Этот чат') AS title,
            COALESCE(SUM(msg_count), 0)::BIGINT AS msgs,
            COALESCE(SUM(sticker_count), 0)::BIGINT AS stickers,
            COALESCE(SUM(gif_count), 0)::BIGINT AS gifs,
            COALESCE(SUM(video_count + video_note_count), 0)::BIGINT AS videos,
            COALESCE(SUM(photo_count), 0)::BIGINT AS photos,
            COALESCE(SUM(voice_count), 0)::BIGINT AS voices,
            COALESCE(SUM(doc_count), 0)::BIGINT AS files,
            COALESCE(
                (SELECT created_at FROM messages WHERE chat_id = $1 ORDER BY created_at ASC LIMIT 1),
                (SELECT created_at FROM chats WHERE chat_id = $1)
            ) AS first_seen
        FROM user_chat_counters
        WHERE chat_id = $1
        "#,
    )
    .bind(chat_id)
    .fetch_one(pool);

    let (row, rank) = match precomputed_rank {
        Some(r) => (combined_fut.await?, r),
        None => {
            let (row_res, rank_res) =
                tokio::join!(combined_fut, get_chat_activity_rank(pool, chat_id));
            (row_res?, rank_res?)
        }
    };

    let tracking_days = row
        .first_seen
        .map(|ts| ((Utc::now() - ts).num_days()).max(1))
        .unwrap_or(1);

    Ok(ChatStatSummary {
        title: row.title,
        total_messages: row.msgs,
        stickers: row.stickers,
        gifs: row.gifs,
        videos: row.videos,
        photos: row.photos,
        voices: row.voices,
        files: row.files,
        activity_rank: rank,
        tracking_days,
    })
}

#[derive(FromRow)]
struct UserAndChatTotalsRow {
    user_msgs: i64,
    chat_msgs: i64,
    user_stickers: i64,
    chat_stickers: i64,
    user_gifs: i64,
    chat_gifs: i64,
    user_videos: i64,
    chat_videos: i64,
    user_photos: i64,
    chat_photos: i64,
    user_voices: i64,
    chat_voices: i64,
    user_files: i64,
    chat_files: i64,
    user_commands: i64,
    chat_commands: i64,
}

pub async fn get_user_chat_stats(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
) -> AppResult<Option<UserChatStatSummary>> {
    let totals = sqlx::query_as::<_, UserAndChatTotalsRow>(
        r#"
        SELECT
            COALESCE(SUM(msg_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_msgs,
            COALESCE(SUM(msg_count), 0)::BIGINT AS chat_msgs,
            COALESCE(SUM(sticker_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_stickers,
            COALESCE(SUM(sticker_count), 0)::BIGINT AS chat_stickers,
            COALESCE(SUM(gif_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_gifs,
            COALESCE(SUM(gif_count), 0)::BIGINT AS chat_gifs,
            COALESCE(SUM(video_count + video_note_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_videos,
            COALESCE(SUM(video_count + video_note_count), 0)::BIGINT AS chat_videos,
            COALESCE(SUM(photo_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_photos,
            COALESCE(SUM(photo_count), 0)::BIGINT AS chat_photos,
            COALESCE(SUM(voice_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_voices,
            COALESCE(SUM(voice_count), 0)::BIGINT AS chat_voices,
            COALESCE(SUM(doc_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_files,
            COALESCE(SUM(doc_count), 0)::BIGINT AS chat_files,
            COALESCE(SUM(command_count) FILTER (WHERE user_id = $2), 0)::BIGINT AS user_commands,
            COALESCE(SUM(command_count), 0)::BIGINT AS chat_commands
        FROM user_chat_counters
        WHERE chat_id = $1
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    if totals.user_msgs == 0 {
        return Ok(None);
    }

    let lexicon_fut = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM word_stats WHERE chat_id = $1 AND user_id = $2",
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_one(pool);

    let top_words_fut = sqlx::query_as::<_, WordCount>(
        r#"
        SELECT word, cnt
        FROM word_stats
        WHERE chat_id = $1 AND user_id = $2
        ORDER BY cnt DESC, word ASC
        LIMIT 5
        "#,
    )
    .bind(chat_id)
    .bind(user_id)
    .fetch_all(pool);

    let (lexicon_size, top_words) = tokio::try_join!(lexicon_fut, top_words_fut)?;

    Ok(Some(UserChatStatSummary {
        user_messages: totals.user_msgs,
        chat_messages: totals.chat_msgs,
        stickers: totals.user_stickers,
        chat_stickers: totals.chat_stickers,
        photos: totals.user_photos,
        chat_photos: totals.chat_photos,
        gifs: totals.user_gifs,
        chat_gifs: totals.chat_gifs,
        videos: totals.user_videos,
        chat_videos: totals.chat_videos,
        voices: totals.user_voices,
        chat_voices: totals.chat_voices,
        files: totals.user_files,
        chat_files: totals.chat_files,
        commands: totals.user_commands,
        chat_commands: totals.chat_commands,
        lexicon_size,
        top_words,
    }))
}

#[derive(FromRow)]
struct GlobalTotalsRow {
    total_messages: i64,
    total_words: i64,
    total_emojis: i64,
    common_chats: i64,
}

pub async fn get_user_global_stats(
    pool: &PgPool,
    user_id: i64,
) -> AppResult<UserGlobalStatSummary> {
    let totals_fut = sqlx::query_as::<_, GlobalTotalsRow>(
        r#"
        SELECT
            COALESCE(SUM(msg_count), 0)::BIGINT AS total_messages,
            COALESCE(SUM(word_count), 0)::BIGINT AS total_words,
            COALESCE(SUM(emoji_count), 0)::BIGINT AS total_emojis,
            COUNT(*)::BIGINT AS common_chats
        FROM user_chat_counters
        WHERE user_id = $1 AND chat_id < 0
        "#,
    )
    .bind(user_id)
    .fetch_one(pool);

    let lexicon_fut = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*)::BIGINT FROM user_word_stats WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool);

    let top_words_fut = get_user_top_words(pool, user_id, 5);

    let (totals_res, lexicon_res, top_words_res) =
        tokio::join!(totals_fut, lexicon_fut, top_words_fut);

    let totals = totals_res?;
    let lexicon_size = lexicon_res?;
    let top_words = top_words_res?;

    Ok(UserGlobalStatSummary {
        total_messages: totals.total_messages,
        total_words: totals.total_words,
        total_emojis: totals.total_emojis,
        lexicon_size,
        common_chats: totals.common_chats,
        top_words,
    })
}

pub async fn get_user_top_words(
    pool: &PgPool,
    user_id: i64,
    limit: i64,
) -> AppResult<Vec<WordCount>> {
    let rows = sqlx::query_as::<_, WordCount>(
        r#"
        SELECT word, cnt
        FROM user_word_stats
        WHERE user_id = $1
        ORDER BY cnt DESC, word ASC
        LIMIT $2
        "#,
    )
    .bind(user_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_chat_top_words(
    pool: &PgPool,
    chat_id: i64,
    limit: i64,
) -> AppResult<Vec<WordCount>> {
    let rows = sqlx::query_as::<_, WordCount>(
        r#"
        SELECT word, cnt
        FROM chat_word_stats
        WHERE chat_id = $1
        ORDER BY cnt DESC, word ASC
        LIMIT $2
        "#,
    )
    .bind(chat_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
