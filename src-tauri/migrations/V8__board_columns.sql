-- Board columns a project sets up for itself. Each one sits inside a stage
-- (todo, in_progress or review), so the WIP limit, Today, History and the
-- command line still see the stage: a task in a custom column keeps that
-- stage as its status.
--
-- A row with builtin = 1 is not a column of its own: it renames the stage's
-- own column (todo, in_progress, review or done) on that project's board.
CREATE TABLE board_columns (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id),
    stage      TEXT NOT NULL CHECK (stage IN ('todo', 'in_progress', 'review', 'done')),
    name       TEXT NOT NULL,
    builtin    INTEGER NOT NULL DEFAULT 0,
    position   REAL NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);

CREATE INDEX idx_board_columns_project ON board_columns (project_id);

-- The custom column a task sits in; NULL is its stage's own column.
ALTER TABLE tickets ADD COLUMN board_column_id TEXT REFERENCES board_columns (id);
