-- Releases, the Cancelled status and History.
--
-- tickets is rebuilt because SQLite cannot change a CHECK constraint in
-- place. The migration runner turns foreign keys off around this and runs
-- foreign_key_check afterwards (see Db::migrate).

CREATE TABLE releases (
    id             TEXT PRIMARY KEY NOT NULL,
    project_id     TEXT NOT NULL REFERENCES projects (id),
    name           TEXT NOT NULL,
    status         TEXT NOT NULL DEFAULT 'planned' CHECK (status IN ('planned', 'in_progress', 'shipped')),
    due_date       TEXT,
    notes          TEXT NOT NULL DEFAULT '',
    checklist_json TEXT NOT NULL DEFAULT '[]',
    shipped_at     INTEGER,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    deleted_at     INTEGER,
    device_id      TEXT NOT NULL
);
CREATE INDEX idx_releases_project ON releases (project_id, deleted_at);

CREATE TABLE tickets_v3 (
    id               TEXT PRIMARY KEY NOT NULL,
    project_id       TEXT NOT NULL REFERENCES projects (id),
    number           INTEGER,
    temp_key         TEXT,
    title            TEXT NOT NULL,
    description_json TEXT,
    status           TEXT NOT NULL DEFAULT 'backlog'
                     CHECK (status IN ('inbox', 'backlog', 'todo', 'in_progress', 'review', 'done', 'cancelled')),
    priority         TEXT NOT NULL DEFAULT 'medium' CHECK (priority IN ('urgent', 'high', 'medium', 'low')),
    type             TEXT NOT NULL DEFAULT 'task' CHECK (type IN ('task', 'bug', 'feature', 'chore')),
    estimate_minutes INTEGER,
    due_date         TEXT,
    epic_id          TEXT REFERENCES epics (id),
    release_id       TEXT REFERENCES releases (id),
    parked           INTEGER NOT NULL DEFAULT 0,
    blocked          INTEGER NOT NULL DEFAULT 0,
    position         REAL NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL,
    -- When the ticket was closed: moved to Done or Cancelled.
    done_at          INTEGER,
    cancel_reason    TEXT,
    -- When the weekly close moved it to History.
    archived_at      INTEGER,
    deleted_at       INTEGER,
    device_id        TEXT NOT NULL,
    UNIQUE (project_id, number)
);

INSERT INTO tickets_v3 (
    id, project_id, number, temp_key, title, description_json, status, priority, type,
    estimate_minutes, due_date, epic_id, parked, blocked, position, created_at, updated_at,
    done_at, deleted_at, device_id
)
SELECT
    id, project_id, number, temp_key, title, description_json, status, priority, type,
    estimate_minutes, due_date, epic_id, parked, blocked, position, created_at, updated_at,
    done_at, deleted_at, device_id
FROM tickets;

DROP TABLE tickets;
ALTER TABLE tickets_v3 RENAME TO tickets;

CREATE INDEX idx_tickets_board ON tickets (project_id, status, parked, deleted_at);
CREATE INDEX idx_tickets_status ON tickets (status);
CREATE INDEX idx_tickets_due ON tickets (due_date);
CREATE INDEX idx_tickets_release ON tickets (release_id);
CREATE INDEX idx_tickets_archived ON tickets (archived_at);
