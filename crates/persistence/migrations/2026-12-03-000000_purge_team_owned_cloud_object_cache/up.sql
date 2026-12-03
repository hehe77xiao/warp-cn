-- Team-owned Drive objects are no longer representable in this fork: the cached-permission
-- hydration path (`owner_for_permissions`) has no TEAM arm, and an object whose permissions
-- cannot be decoded is skipped entirely. Purge those cache rows explicitly so the database
-- does not keep object records that can never be loaded.
--
-- `object_permissions` cascades from `object_metadata`, but `PRAGMA foreign_keys` is per
-- connection, so remove the permission rows by hand instead of relying on the cascade.
DELETE FROM object_metadata
 WHERE id IN (
    SELECT object_metadata_id FROM object_permissions WHERE subject_type = 'TEAM'
 );

DELETE FROM object_permissions WHERE subject_type = 'TEAM';
