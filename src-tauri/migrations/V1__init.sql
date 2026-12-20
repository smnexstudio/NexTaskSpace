-- NexTaskSpace schema v1.
-- Rules (PLAN.md section 4): UUIDv7 text primary keys, UTC millisecond timestamps,
-- synced tables carry updated_at, deleted_at (soft delete only) and device_id.

CREATE TABLE projects (
    id               TEXT PRIMARY KEY NOT NULL,
    key              TEXT NOT NULL UNIQUE,
    name             TEXT NOT NULL,
    color            TEXT NOT NULL,
    status           TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'paused', 'archived')),
    next_number      INTEGER NOT NULL DEFAULT 1,
    last_activity_at INTEGER,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    deleted_at       INTEGER,
    device_id        TEXT NOT NULL
);

CREATE TABLE epics (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id),
    title      TEXT NOT NULL,
    color      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);

CREATE TABLE tickets (
    id               TEXT PRIMARY KEY NOT NULL,
    project_id       TEXT NOT NULL REFERENCES projects (id),
    number           INTEGER,
    temp_key         TEXT,
    title            TEXT NOT NULL,
    description_json TEXT,
    status           TEXT NOT NULL DEFAULT 'backlog'
                     CHECK (status IN ('inbox', 'backlog', 'todo', 'in_progress', 'review', 'done')),
    priority         TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('urgent', 'high', 'medium', 'low')),
    type             TEXT NOT NULL DEFAULT 'task' CHECK (type IN ('task', 'bug', 'feature', 'chore')),
    estimate_minutes INTEGER,
    due_date         TEXT,
    epic_id          TEXT REFERENCES epics (id),
    parked           INTEGER NOT NULL DEFAULT 0,
    blocked          INTEGER NOT NULL DEFAULT 0,
    position         REAL NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    done_at          INTEGER,
    deleted_at       INTEGER,
    device_id        TEXT NOT NULL,
    UNIQUE (project_id, number)
);
CREATE INDEX idx_tickets_board ON tickets (project_id, status, parked, deleted_at);
CREATE INDEX idx_tickets_status ON tickets (status);
CREATE INDEX idx_tickets_due ON tickets (due_date);

CREATE TABLE labels (
    id         TEXT PRIMARY KEY NOT NULL,
    name       TEXT NOT NULL UNIQUE,
    color      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);

CREATE TABLE ticket_labels (
    id         TEXT PRIMARY KEY NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    label_id   TEXT NOT NULL REFERENCES labels (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL,
    UNIQUE (ticket_id, label_id)
);

CREATE TABLE comments (
    id         TEXT PRIMARY KEY NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    body_json  TEXT NOT NULL,
    author     TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    edited_at  INTEGER,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);
CREATE INDEX idx_comments_ticket ON comments (ticket_id);

CREATE TABLE attachments (
    id         TEXT PRIMARY KEY NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    sha256     TEXT NOT NULL,
    filename   TEXT NOT NULL,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    width      INTEGER,
    height     INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);
CREATE INDEX idx_attachments_ticket ON attachments (ticket_id);
CREATE INDEX idx_attachments_sha ON attachments (sha256);

CREATE TABLE today_plan (
    id         TEXT PRIMARY KEY NOT NULL,
    date       TEXT NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    position   REAL NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL,
    UNIQUE (date, ticket_id)
);

-- Local only: one row per user-level action, for the activity timeline and agent Undo.
CREATE TABLE activity_log (
    id          TEXT PRIMARY KEY NOT NULL,
    ts          INTEGER NOT NULL,
    actor       TEXT NOT NULL,
    action      TEXT NOT NULL,
    entity      TEXT NOT NULL,
    entity_id   TEXT NOT NULL,
    before_json TEXT,
    after_json  TEXT,
    undone_at   INTEGER
);
CREATE INDEX idx_activity_ts ON activity_log (ts);
CREATE INDEX idx_activity_entity ON activity_log (entity, entity_id);

-- Local only: one row per changed field, for sync.
CREATE TABLE change_log (
    id         TEXT PRIMARY KEY NOT NULL,
    table_name TEXT NOT NULL,
    row_id     TEXT NOT NULL,
    field      TEXT NOT NULL,
    value_json TEXT NOT NULL,
    ts         INTEGER NOT NULL,
    device_id  TEXT NOT NULL,
    synced     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_change_log_unsynced ON change_log (synced, ts);

-- Local only.
CREATE TABLE mcp_clients (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    token_hash   TEXT NOT NULL,
    scopes_json  TEXT NOT NULL,
    created_at   INTEGER NOT NULL,
    last_seen_at INTEGER,
    revoked_at   INTEGER
);

-- Local only.
CREATE TABLE settings (
    key        TEXT PRIMARY KEY NOT NULL,
    value_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
