-- Labels belong to one project. Names are unique per project, ignoring
-- case, among labels that are not deleted.
--
-- Existing labels were global. Each one is copied into every project whose
-- tickets use it (the first project keeps the original id, others get a new
-- one) and ticket links point at their project's copy. A label no ticket
-- uses is copied into every project that is not deleted.

CREATE TABLE label_split (
    old_id     TEXT NOT NULL,
    project_id TEXT NOT NULL,
    new_id     TEXT NOT NULL
);

INSERT INTO label_split (old_id, project_id, new_id)
WITH pairs AS (
    SELECT DISTINCT tl.label_id AS old_id, t.project_id AS project_id
    FROM ticket_labels tl JOIN tickets t ON t.id = tl.ticket_id
    UNION
    SELECT l.id, p.id
    FROM labels l, projects p
    WHERE p.deleted_at IS NULL
      AND NOT EXISTS (SELECT 1 FROM ticket_labels tl WHERE tl.label_id = l.id)
)
SELECT old_id, project_id,
       CASE WHEN project_id = (SELECT MIN(q.project_id) FROM pairs q WHERE q.old_id = pairs.old_id)
            THEN old_id
            ELSE lower(hex(randomblob(4))) || '-' || lower(hex(randomblob(2))) || '-7'
                 || substr(lower(hex(randomblob(2))), 2) || '-'
                 || substr('89ab', 1 + (abs(random()) % 4), 1) || substr(lower(hex(randomblob(2))), 2)
                 || '-' || lower(hex(randomblob(6)))
       END
FROM pairs;

CREATE TABLE labels_new (
    id         TEXT PRIMARY KEY NOT NULL,
    project_id TEXT NOT NULL REFERENCES projects (id),
    name       TEXT NOT NULL,
    color      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER,
    device_id  TEXT NOT NULL
);

INSERT INTO labels_new (id, project_id, name, color, created_at, updated_at, deleted_at, device_id)
SELECT s.new_id, s.project_id, l.name, l.color, l.created_at, l.updated_at, l.deleted_at, l.device_id
FROM label_split s JOIN labels l ON l.id = s.old_id;

UPDATE ticket_labels
SET label_id = (
    SELECT s.new_id FROM label_split s JOIN tickets t ON t.project_id = s.project_id
    WHERE t.id = ticket_labels.ticket_id AND s.old_id = ticket_labels.label_id
)
WHERE EXISTS (
    SELECT 1 FROM label_split s JOIN tickets t ON t.project_id = s.project_id
    WHERE t.id = ticket_labels.ticket_id AND s.old_id = ticket_labels.label_id
);

DROP TABLE labels;
ALTER TABLE labels_new RENAME TO labels;
DROP TABLE label_split;

CREATE UNIQUE INDEX idx_labels_project_name
    ON labels (project_id, name COLLATE NOCASE) WHERE deleted_at IS NULL;
CREATE INDEX idx_labels_project ON labels (project_id);
