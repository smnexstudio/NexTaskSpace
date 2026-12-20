-- Sticky notes: up to five live notes, each shown in its own window on the
-- desktop. Archived notes are kept for 90 days.

CREATE TABLE notes (
    id          TEXT PRIMARY KEY NOT NULL,
    title       TEXT NOT NULL DEFAULT '',
    kind        TEXT NOT NULL DEFAULT 'text' CHECK (kind IN ('text', 'checklist')),
    body        TEXT NOT NULL DEFAULT '',
    items_json  TEXT NOT NULL DEFAULT '[]',
    color       TEXT NOT NULL DEFAULT '#FBF0B8',
    -- 1: above every window; 0: at desktop level, under open windows.
    pinned      INTEGER NOT NULL DEFAULT 0,
    -- 0: hidden from the desktop, still listed in the Notes panel.
    visible     INTEGER NOT NULL DEFAULT 1,
    -- Window position and size on this computer, in physical pixels.
    win_x       INTEGER,
    win_y       INTEGER,
    win_w       INTEGER,
    win_h       INTEGER,
    archived_at INTEGER,
    created_at  INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    deleted_at  INTEGER,
    device_id   TEXT NOT NULL
);
CREATE INDEX idx_notes_live ON notes (deleted_at, archived_at);
