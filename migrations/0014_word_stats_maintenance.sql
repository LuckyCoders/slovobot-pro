-- Track one-time idempotent maintenance jobs executed at startup using Rust logic.
CREATE TABLE IF NOT EXISTS schema_maintenance (
    task_name TEXT PRIMARY KEY,
    completed_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Marks archived messages whose text/counters were counted into analytics so
-- edited_message delta updates only reconcile messages that entered stats.
ALTER TABLE messages
    ADD COLUMN IF NOT EXISTS analytics_counted BOOLEAN NOT NULL DEFAULT FALSE;
