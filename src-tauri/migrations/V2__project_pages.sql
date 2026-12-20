-- Project pages: a one-line project description, and epics with a
-- description and a status so the Epics page can show active and done.
ALTER TABLE projects ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE epics ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE epics ADD COLUMN status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'done'));
