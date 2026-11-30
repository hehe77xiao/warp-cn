-- Teams are removed from this fork: drop the local team cache tables and the
-- per-window team scope column. Drop order is forced by the FK chain added in
-- 2024-12-30-232544 (workspace_teams -> workspaces/teams),
-- 2025-07-23-141051 (team_settings -> teams) and 2026-02-18-183600 (team_members -> teams).
DROP TABLE IF EXISTS team_members;
DROP TABLE IF EXISTS team_settings;
DROP TABLE IF EXISTS workspace_teams;
DROP TABLE IF EXISTS teams;
ALTER TABLE windows DROP COLUMN team_uid;
