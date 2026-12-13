-- Additive, rollback-safe schema for daily chat games («Пидор дня» and «Человек дня»).

CREATE TABLE IF NOT EXISTS daily_game_settings (
    chat_id BIGINT PRIMARY KEY REFERENCES chats(chat_id) ON DELETE CASCADE,
    pool_mode TEXT NOT NULL DEFAULT 'reg' CHECK (pool_mode IN ('reg', 'active')),
    active_days INTEGER NOT NULL DEFAULT 30 CHECK (active_days BETWEEN 1 AND 365),
    timezone TEXT NOT NULL DEFAULT 'Europe/Moscow',
    sticker_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    pidor_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    human_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS daily_game_participants (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    registered BOOLEAN NOT NULL DEFAULT TRUE,
    opted_out BOOLEAN NOT NULL DEFAULT FALSE,
    registered_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_daily_game_participants_chat_reg
    ON daily_game_participants (chat_id, user_id)
    WHERE registered AND NOT opted_out;

CREATE TABLE IF NOT EXISTS daily_game_rolls (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    game_kind TEXT NOT NULL CHECK (game_kind IN ('pidor', 'human')),
    roll_date DATE NOT NULL,
    winner_user_id BIGINT NOT NULL REFERENCES users(user_id) ON DELETE CASCADE,
    triggered_by_user_id BIGINT REFERENCES users(user_id) ON DELETE SET NULL,
    streak_len INTEGER NOT NULL DEFAULT 1 CHECK (streak_len >= 1),
    is_combo BOOLEAN NOT NULL DEFAULT FALSE,
    revealed BOOLEAN NOT NULL DEFAULT TRUE,
    reveal_lease_until TIMESTAMPTZ,
    reveal_lease_token UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, game_kind, roll_date)
);

CREATE INDEX IF NOT EXISTS idx_daily_game_rolls_chat_game_winner
    ON daily_game_rolls (chat_id, game_kind, winner_user_id)
    WHERE revealed;
