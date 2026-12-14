ALTER TABLE chats ADD COLUMN IF NOT EXISTS auto_cleanup_secs INT NULL
    CHECK (auto_cleanup_secs IS NULL OR auto_cleanup_secs = 0 OR auto_cleanup_secs BETWEEN 10 AND 3600);

ALTER TABLE bot_event_notice_deletions ADD COLUMN IF NOT EXISTS deleting BOOLEAN NOT NULL DEFAULT FALSE;
