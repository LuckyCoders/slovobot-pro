-- Safe, read-only PostgreSQL 19 storage and activity snapshot for slovobot-pro (#33).
-- Uses only catalog/stats metadata (no COUNT(*), no full table scans, no message text,
-- no EXPLAIN ANALYZE, no schema changes). Runs with a strict 3-second statement timeout.

BEGIN;
SET TRANSACTION READ ONLY;
SET LOCAL statement_timeout = '3s';

SELECT
    current_database() AS db_name,
    pg_size_pretty(pg_database_size(current_database())) AS db_size,
    pg_database_size(current_database()) AS db_size_bytes,
    d.numbackends,
    d.xact_commit,
    d.xact_rollback,
    d.blks_read,
    d.blks_hit,
    d.tup_inserted,
    d.tup_updated,
    d.tup_deleted,
    d.deadlocks,
    d.temp_files,
    d.temp_bytes,
    d.stats_reset
FROM pg_stat_database d
WHERE d.datname = current_database();

SELECT
    c.relname AS table_name,
    COALESCE(s.n_live_tup, 0) AS live_tuples_est,
    COALESCE(s.n_dead_tup, 0) AS dead_tuples_est,
    pg_relation_size(c.oid) AS heap_bytes,
    COALESCE(pg_total_relation_size(c.reltoastrelid), 0) AS toast_bytes,
    pg_indexes_size(c.oid) AS index_bytes,
    pg_total_relation_size(c.oid) AS total_bytes,
    pg_size_pretty(pg_total_relation_size(c.oid)) AS total_pretty,
    COALESCE(s.n_tup_ins, 0) AS ins,
    COALESCE(s.n_tup_upd, 0) AS upd,
    COALESCE(s.n_tup_del, 0) AS del,
    s.last_autovacuum,
    s.last_autoanalyze
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
LEFT JOIN pg_stat_user_tables s ON s.relid = c.oid
WHERE n.nspname = 'public'
  AND c.relkind = 'r'
ORDER BY pg_total_relation_size(c.oid) DESC;

SELECT
    wal_records,
    wal_fpi,
    wal_bytes,
    pg_size_pretty(wal_bytes) AS wal_pretty,
    stats_reset
FROM pg_stat_wal;

COMMIT;
