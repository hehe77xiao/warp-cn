-- Drop the ambient_agent_panes table first to remove the FK constraint that
-- references pane_nodes, so we can then clean up the pane_leaves rows.
DROP TABLE IF EXISTS ambient_agent_panes;

-- Delete pane_leaves rows for ambient agent (cloud mode) panes. These would
-- otherwise cause "Unrecognized pane kind: ambient_agent" errors in read_node
-- during restoration.
DELETE FROM pane_leaves WHERE kind = 'ambient_agent';

-- Delete the now-orphaned leaf pane_nodes (those with no corresponding
-- pane_leaves row).
DELETE FROM pane_nodes
    WHERE is_leaf = 1
    AND id NOT IN (SELECT pane_node_id FROM pane_leaves);
