-- Additive, rollback-safe schema additions for v1.3.0:
-- 1. Pardon support for mistaken «Без мата» violations (`nofuck_challenges`).
-- 2. Index-only scan on `word_stats` by `user_id` so DM `/me` no longer needs synchronous
--    writes to `user_word_stats` (existing `user_word_stats` table is kept for safe rollback).
-- 3. Staging tables and cursor table for memory-bounded, resumable SQL-chunked backfill.
-- 4. Per-chat privacy settings (`archive_texts`, `delete_archive_on_leave`).

ALTER TABLE nofuck_challenges
    ADD COLUMN IF NOT EXISTS last_broken_started_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS last_broken_best_secs BIGINT,
    ADD COLUMN IF NOT EXISTS last_broken_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS last_broken_rule_id TEXT;

CREATE INDEX IF NOT EXISTS idx_word_stats_user_word
    ON word_stats (user_id, word) INCLUDE (cnt);

CREATE TABLE IF NOT EXISTS word_stats_staging (
    chat_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    word TEXT NOT NULL,
    cnt BIGINT NOT NULL,
    last_used_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, user_id, word)
);

CREATE TABLE IF NOT EXISTS chat_word_stats_staging (
    chat_id BIGINT NOT NULL,
    word TEXT NOT NULL,
    cnt BIGINT NOT NULL,
    PRIMARY KEY (chat_id, word)
);

CREATE TABLE IF NOT EXISTS user_chat_counters_staging (
    chat_id BIGINT NOT NULL,
    user_id BIGINT NOT NULL,
    msg_count BIGINT NOT NULL DEFAULT 0,
    word_count BIGINT NOT NULL DEFAULT 0,
    char_count BIGINT NOT NULL DEFAULT 0,
    emoji_count BIGINT NOT NULL DEFAULT 0,
    command_count BIGINT NOT NULL DEFAULT 0,
    photo_count BIGINT NOT NULL DEFAULT 0,
    video_count BIGINT NOT NULL DEFAULT 0,
    voice_count BIGINT NOT NULL DEFAULT 0,
    video_note_count BIGINT NOT NULL DEFAULT 0,
    sticker_count BIGINT NOT NULL DEFAULT 0,
    gif_count BIGINT NOT NULL DEFAULT 0,
    doc_count BIGINT NOT NULL DEFAULT 0,
    reply_count BIGINT NOT NULL DEFAULT 0,
    forward_count BIGINT NOT NULL DEFAULT 0,
    last_msg_at TIMESTAMPTZ,
    PRIMARY KEY (chat_id, user_id)
);

CREATE TABLE IF NOT EXISTS backfill_progress (
    task_name TEXT PRIMARY KEY,
    last_chat_id BIGINT NOT NULL DEFAULT 0,
    last_message_id INTEGER NOT NULL DEFAULT 0,
    processed_rows BIGINT NOT NULL DEFAULT 0,
    fingerprint TEXT NOT NULL,
    completed BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

ALTER TABLE chats
    ADD COLUMN IF NOT EXISTS archive_texts BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS delete_archive_on_leave BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE messages
    ADD COLUMN IF NOT EXISTS text_redacted BOOLEAN NOT NULL DEFAULT FALSE;

-- One-time idempotent scrub of historical Contact / Location / Venue PII payloads
-- recorded before v1.3.0 (live /q continues to render from incoming Telegram messages).
UPDATE messages
SET special_payload = NULL
WHERE special_payload IS NOT NULL
  AND special_payload->>'kind' IN ('contact', 'location');
