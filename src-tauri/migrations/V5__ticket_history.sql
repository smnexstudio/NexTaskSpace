-- Per-ticket history: one row per changed field, with old and new values
-- as JSON text. Undo never removes a row; it adds one whose undone_of
-- points at the row it reverses.

CREATE TABLE ticket_event (
    id         TEXT PRIMARY KEY NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    at         INTEGER NOT NULL,
    -- 'user', 'agent:<name>', 'cli' or 'system'.
    actor      TEXT NOT NULL,
    -- title, description, status, priority, type, epic, release, labels,
    -- due, estimate, parked, blocked, archived, project, cancel_reason,
    -- comment, created, deleted.
    field      TEXT NOT NULL,
    old_value  TEXT,
    new_value  TEXT,
    -- Events written by one change share a batch id.
    batch_id   TEXT NOT NULL,
    undone_of  TEXT REFERENCES ticket_event (id),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);
CREATE INDEX idx_ticket_event_ticket ON ticket_event (ticket_id, at);
CREATE INDEX idx_ticket_event_at ON ticket_event (at);
CREATE INDEX idx_ticket_event_batch ON ticket_event (batch_id);
CREATE INDEX idx_ticket_event_undone ON ticket_event (undone_of);

-- Full description bodies; description events hold revision ids.
CREATE TABLE ticket_revision (
    id         TEXT PRIMARY KEY NOT NULL,
    ticket_id  TEXT NOT NULL REFERENCES tickets (id),
    body       TEXT,
    at         INTEGER NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);
CREATE INDEX idx_ticket_revision_ticket ON ticket_revision (ticket_id, at);
