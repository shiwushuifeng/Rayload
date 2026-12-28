-- Download history persistence: stores completed/errored task records
-- independently from the aria2 session file (which only keeps active tasks).
CREATE TABLE IF NOT EXISTS download_history (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  gid           TEXT    NOT NULL UNIQUE,
  name          TEXT    NOT NULL,
  uri           TEXT,
  dir           TEXT,
  total_length  INTEGER DEFAULT 0,
  status        TEXT    NOT NULL,
  task_type     TEXT    DEFAULT 'uri',
  added_at      DATETIME,
  created_at    DATETIME DEFAULT CURRENT_TIMESTAMP,
  completed_at  DATETIME,
  meta          TEXT
);

CREATE INDEX IF NOT EXISTS idx_dh_status    ON download_history(status);
CREATE INDEX IF NOT EXISTS idx_dh_completed ON download_history(completed_at);

-- Default database browsing reads in index order without a temporary sort.
CREATE INDEX IF NOT EXISTS idx_dh_order
  ON download_history(COALESCE(added_at, completed_at) DESC, id DESC);
CREATE TABLE IF NOT EXISTS task_birth (gid TEXT PRIMARY KEY, added_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP);
CREATE TABLE IF NOT EXISTS bt_selection (
    gid TEXT PRIMARY KEY,
    policy TEXT NOT NULL,
    deferred INTEGER NOT NULL DEFAULT 0 CHECK(deferred IN (0, 1))
);
-- HTTP Basic Auth credentials scoped by normalized URL origin.
CREATE TABLE IF NOT EXISTS http_auth_credentials (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  origin        TEXT     NOT NULL,
  username      TEXT     NOT NULL,
  password      TEXT     NOT NULL,
  created_at    DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at    DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  last_used_at  DATETIME,
  UNIQUE(origin, username)
);

CREATE INDEX IF NOT EXISTS idx_http_auth_credentials_origin
  ON http_auth_credentials(origin);

-- Version 6 kept browser handoff receipts; handoffs no longer persist.
DROP TABLE IF EXISTS download_submissions;

CREATE TABLE IF NOT EXISTS file_renames (
    gid TEXT PRIMARY KEY REFERENCES download_history(gid) ON DELETE CASCADE,
    old_path TEXT NOT NULL,
    new_path TEXT NOT NULL,
    name TEXT NOT NULL
);

-- Cached file digests keyed by path + size + mtime; an unchanged file returns
-- instantly instead of being read again. One row per algorithm so enabling a
-- new algorithm only computes what is missing.
CREATE TABLE IF NOT EXISTS file_hash_cache (
  path        TEXT    NOT NULL,
  size        INTEGER NOT NULL,
  mtime_secs  INTEGER NOT NULL,
  algorithm   TEXT    NOT NULL,
  digest      TEXT    NOT NULL,
  computed_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (path, size, mtime_secs, algorithm)
);

-- WebDAV remote targets (secrets are never stored in SQLite; they live in the OS vault).
CREATE TABLE IF NOT EXISTS webdav_targets (
  id          TEXT    PRIMARY KEY,
  name        TEXT    NOT NULL,
  base_url    TEXT    NOT NULL,
  remote_dir  TEXT    NOT NULL DEFAULT '/',
  username    TEXT    NOT NULL DEFAULT '',
  verify_tls  INTEGER NOT NULL DEFAULT 1 CHECK(verify_tls IN (0, 1)),
  created_at  DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
  updated_at  DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Persistent WebDAV upload bindings for tasks downloaded to local staging.
CREATE TABLE IF NOT EXISTS task_webdav_uploads (
  gid              TEXT    PRIMARY KEY,
  target_id        TEXT    NOT NULL,
  target_name      TEXT    NOT NULL,
  remote_dir       TEXT    NOT NULL,
  remote_filename  TEXT,
  staging_path     TEXT    NOT NULL,
  local_size       INTEGER NOT NULL DEFAULT 0,
  uploaded_bytes   INTEGER NOT NULL DEFAULT 0,
  state            TEXT    NOT NULL,
  error_code       TEXT,
  error_message    TEXT,
  updated_at       DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);

CREATE INDEX IF NOT EXISTS idx_task_webdav_state ON task_webdav_uploads(state);
