-- Sync between a person's own devices on the local network. Off until it is
-- turned on in Settings › Sync.

-- Finds the newest change of one field, which wins when devices disagree.
CREATE INDEX idx_change_log_field ON change_log (table_name, row_id, field, ts);

-- Local only: devices paired with this one. Each pair has its own key, made
-- from the one-time pairing code, so removing a device ends its access.
CREATE TABLE sync_peers (
    id           TEXT PRIMARY KEY NOT NULL,
    name         TEXT NOT NULL,
    platform     TEXT NOT NULL,
    key_hex      TEXT NOT NULL,
    -- Their change_log position this device has received up to.
    cursor       INTEGER NOT NULL DEFAULT 0,
    paired_at    INTEGER NOT NULL,
    last_sync_at INTEGER
);

-- Local only: rows a received change could not be written to yet (a parent
-- row had not arrived). Tried again on every sync.
CREATE TABLE sync_pending (
    table_name TEXT NOT NULL,
    row_id     TEXT NOT NULL,
    PRIMARY KEY (table_name, row_id)
);
