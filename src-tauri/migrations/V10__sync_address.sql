-- Local only: an address typed in for a paired device ("192.168.1.20:47100"),
-- tried when device discovery cannot find it (networks that block mDNS).
ALTER TABLE sync_peers ADD COLUMN address TEXT;
