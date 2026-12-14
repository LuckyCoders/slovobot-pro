-- Partial index for fast (<5ms) quote candidate sampling on archived messages.
-- Applied at startup before polling begins, so standard CREATE INDEX avoids
-- advisory-lock deadlocks with concurrent sqlx::migrate!() callers in tests.
CREATE INDEX IF NOT EXISTS idx_messages_quiz_candidates
    ON messages (chat_id, created_at DESC)
    WHERE text IS NOT NULL
      AND text_redacted = FALSE
      AND forward_origin IS NULL
      AND sender_chat_id IS NULL
      AND user_id IS NOT NULL;
