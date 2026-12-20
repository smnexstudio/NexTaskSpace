-- Agents use the ntscli-task command line and its skill instead of MCP. The MCP
-- clients and their token hashes go; the read-only switch for agents stays,
-- under its new name.
DROP TABLE IF EXISTS mcp_clients;
UPDATE settings SET key = 'agents_can_change' WHERE key = 'mcp_allow_changes';
DELETE FROM settings WHERE key IN ('mcp_enabled', 'mcp_port', 'mcp_allow_changes');
