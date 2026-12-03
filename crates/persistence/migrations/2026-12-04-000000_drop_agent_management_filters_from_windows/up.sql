-- The Agent Management View (cloud agent console) is removed in this fork, and its
-- persisted per-window filter state has no reader left. Drop the column so restored
-- windows do not carry state nothing can decode.
ALTER TABLE windows DROP COLUMN agent_management_filters;
