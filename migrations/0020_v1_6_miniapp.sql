-- v1.6.0: Telegram Mini App (7th chat module: Guess the Quote + Chat Stats / Wrapped)

ALTER TABLE chats
    ADD COLUMN IF NOT EXISTS module_miniapp BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS quiz_profanity_filter BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS quiz_last_summary_date DATE;

-- Existing group/supergroup chats get Mini App enabled automatically (active once WEBAPP_ENABLED=true);
-- brand-new chats created after this migration default to FALSE until an admin enables it in /settings.
UPDATE chats
SET module_miniapp = TRUE
WHERE chat_type IN ('group', 'supergroup');

-- Per-chat personal opt-out from «Угадай цитату» (/quiz_off or toggle in Mini App).
CREATE TABLE IF NOT EXISTS quote_game_opt_out (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    opted_out_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, user_id)
);

-- Fixed daily 5-question round per (chat_id, local round_date) so all members play the same quotes.
CREATE TABLE IF NOT EXISTS quote_game_daily_rounds (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    round_date DATE NOT NULL,
    seed_version SMALLINT NOT NULL DEFAULT 1,
    questions_json JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, round_date)
);

-- Active and completed quiz sessions (Daily and Party modes).
CREATE TABLE IF NOT EXISTS quote_game_sessions (
    id BIGSERIAL PRIMARY KEY,
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('daily', 'party_all', 'party_gold', 'party_fresh', 'party_old')),
    round_date DATE,
    questions_json JSONB NOT NULL,
    current_index SMALLINT NOT NULL DEFAULT 0,
    question_served_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    answers_json JSONB NOT NULL DEFAULT '[]'::jsonb,
    score INTEGER NOT NULL DEFAULT 0,
    streak SMALLINT NOT NULL DEFAULT 0,
    lives SMALLINT NOT NULL DEFAULT 3,
    used_hints SMALLINT NOT NULL DEFAULT 0,
    hinted_question_index SMALLINT,
    finished_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_quote_game_sessions_daily_unique
    ON quote_game_sessions (chat_id, user_id, round_date)
    WHERE mode = 'daily' AND round_date IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_quote_game_sessions_user_recent
    ON quote_game_sessions (chat_id, user_id, created_at DESC);

-- Completed Daily scores for leaderboard, streaks, and evening group summary.
CREATE TABLE IF NOT EXISTS quote_game_daily_scores (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    round_date DATE NOT NULL,
    score INTEGER NOT NULL,
    correct_count SMALLINT NOT NULL,
    total_count SMALLINT NOT NULL,
    result_grid TEXT NOT NULL,
    duration_ms INTEGER NOT NULL,
    completed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, user_id, round_date)
);

CREATE INDEX IF NOT EXISTS idx_quote_game_daily_scores_board
    ON quote_game_daily_scores (chat_id, round_date, score DESC, duration_ms ASC);
