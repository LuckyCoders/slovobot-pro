-- v1.7.0 Wave 1: chat tags with voting, word categories (slang/toxic dictionaries and
-- per-user stats) and the "Табу" game. Additive and idempotent: safe to re-run.

ALTER TABLE chats
    ADD COLUMN IF NOT EXISTS tag_votes_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS tag_vote_quorum SMALLINT NOT NULL DEFAULT 3,
    ADD COLUMN IF NOT EXISTS tag_vote_duration_mins SMALLINT NOT NULL DEFAULT 15,
    ADD COLUMN IF NOT EXISTS taboo_admin_only BOOLEAN NOT NULL DEFAULT FALSE;

-- Open tag votes: propose to add or remove a tag on a chat member.
-- proposed_tag = '' means "remove the current tag".
CREATE TABLE IF NOT EXISTS tag_votes (
    id BIGSERIAL PRIMARY KEY,
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    message_thread_id INT,
    poll_message_id INT,
    target_user_id BIGINT NOT NULL,
    proposer_user_id BIGINT NOT NULL,
    proposed_tag TEXT NOT NULL,
    previous_tag TEXT,
    quorum SMALLINT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open'
        CHECK (status IN ('open', 'applying', 'applied', 'rejected', 'vetoed', 'cancelled', 'failed')),
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved_at TIMESTAMPTZ
);

-- Timer scan for expiring votes and unique "one active vote per target" invariant.
CREATE INDEX IF NOT EXISTS idx_tag_votes_open_expires
    ON tag_votes (status, expires_at) WHERE status = 'open';
CREATE UNIQUE INDEX IF NOT EXISTS idx_tag_votes_open_target
    ON tag_votes (chat_id, target_user_id) WHERE status IN ('open', 'applying');

-- One ballot per user per vote; vote = 1 (for) or -1 (against).
CREATE TABLE IF NOT EXISTS tag_vote_ballots (
    vote_id BIGINT NOT NULL REFERENCES tag_votes(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    vote SMALLINT NOT NULL CHECK (vote IN (-1, 1)),
    voted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (vote_id, user_id)
);

-- Per-chat editable word dictionaries (built-in defaults live in the code).
CREATE TABLE IF NOT EXISTS chat_word_dictionaries (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    category TEXT NOT NULL CHECK (category IN ('slang', 'toxic')),
    word TEXT NOT NULL,
    added_by BIGINT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (chat_id, category, word)
);

-- Daily per-user counters of mat/slang/toxic hits for /words_top and Mini App.
CREATE TABLE IF NOT EXISTS word_category_stats (
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    category TEXT NOT NULL CHECK (category IN ('mat', 'slang', 'toxic')),
    day DATE NOT NULL,
    cnt INT NOT NULL DEFAULT 0,
    PRIMARY KEY (chat_id, user_id, category, day)
);

-- Leaderboard scans: latest days per chat and category.
CREATE INDEX IF NOT EXISTS idx_word_category_stats_board
    ON word_category_stats (chat_id, category, day DESC);

-- Active and finished "Табу" rounds.
CREATE TABLE IF NOT EXISTS taboo_rounds (
    id BIGSERIAL PRIMARY KEY,
    chat_id BIGINT NOT NULL REFERENCES chats(chat_id) ON DELETE CASCADE,
    message_thread_id INT,
    announce_message_id INT,
    creator_user_id BIGINT NOT NULL,
    category TEXT NOT NULL,
    words TEXT[] NOT NULL,
    duration_secs INT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'finished', 'cancelled')),
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ends_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ
);

-- Finisher scan and unique "one active round per chat" invariant.
CREATE INDEX IF NOT EXISTS idx_taboo_rounds_active_ends
    ON taboo_rounds (status, ends_at) WHERE status = 'active';
CREATE UNIQUE INDEX IF NOT EXISTS idx_taboo_rounds_active_chat
    ON taboo_rounds (chat_id) WHERE status = 'active';

CREATE TABLE IF NOT EXISTS taboo_participants (
    round_id BIGINT NOT NULL REFERENCES taboo_rounds(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL,
    joined_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    broken_at TIMESTAMPTZ,
    broken_word TEXT,
    breaks_count INT NOT NULL DEFAULT 0,
    PRIMARY KEY (round_id, user_id)
);

-- Immutable audit log of banned-word hits per message (idempotent upserts by PK).
CREATE TABLE IF NOT EXISTS taboo_events (
    round_id BIGINT NOT NULL REFERENCES taboo_rounds(id) ON DELETE CASCADE,
    chat_id BIGINT NOT NULL,
    message_id INT NOT NULL,
    user_id BIGINT NOT NULL,
    matched_word TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (round_id, chat_id, message_id)
);
