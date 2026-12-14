ALTER TABLE chats
    ADD COLUMN module_stats BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN module_reputation BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN module_quotes BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN module_daily BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN module_challenges BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN module_fun BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN delete_trigger_commands BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN home_thread_id BIGINT,
    ADD COLUMN weekly_digest_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN weekly_digest_last_sent_week TEXT,
    ADD COLUMN daily_autodraw_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN daily_autodraw_hour SMALLINT NOT NULL DEFAULT 12 CHECK (daily_autodraw_hour BETWEEN 0 AND 23),
    ADD COLUMN daily_autodraw_last_attempt DATE,
    ADD COLUMN welcome_message_id INT;

-- Existing groups only get auto-draw enabled if they already played daily games.
UPDATE chats c
SET daily_autodraw_enabled = EXISTS (
    SELECT 1 FROM daily_game_rolls r WHERE r.chat_id = c.chat_id
);

ALTER TABLE chats
    ALTER COLUMN module_daily SET DEFAULT FALSE,
    ALTER COLUMN module_challenges SET DEFAULT FALSE,
    ALTER COLUMN module_fun SET DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS quote_sticker_contexts (
    chat_id BIGINT NOT NULL,
    sticker_message_id INT NOT NULL,
    source_message_id INT,
    thread_id BIGINT,
    payload_json JSONB NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    saved_to_pack BOOLEAN NOT NULL DEFAULT FALSE,
    PRIMARY KEY (chat_id, sticker_message_id)
);

CREATE INDEX IF NOT EXISTS idx_quote_sticker_contexts_expires
    ON quote_sticker_contexts (expires_at);

CREATE TABLE IF NOT EXISTS quote_pack_votes (
    chat_id BIGINT NOT NULL,
    sticker_message_id INT NOT NULL,
    user_id BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, sticker_message_id, user_id),
    FOREIGN KEY (chat_id, sticker_message_id)
        REFERENCES quote_sticker_contexts (chat_id, sticker_message_id)
        ON DELETE CASCADE
);

-- The message timestamp is created_at, already indexed by idx_messages_chat_created.
