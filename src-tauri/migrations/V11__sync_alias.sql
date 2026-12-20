-- Local only: a name for a paired device, shown on this computer in place of
-- the name the device gives itself.
ALTER TABLE sync_peers ADD COLUMN alias TEXT;
