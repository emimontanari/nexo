-- Leave types become editable from the admin console (issue #51): each
-- type gets a line icon (a slug of the fixed set in
-- src/vacaciones/admin/icons.rs) and can be archived. An archived type is
-- no longer offered for new requests; existing requests keep pointing at
-- it, so they keep their name, icon and balance rule. Additive only: safe
-- on a populated database and on an empty one.
ALTER TABLE leave_types
    ADD COLUMN icon TEXT NOT NULL DEFAULT 'calendar-days',
    ADD COLUMN archived_at TIMESTAMPTZ NULL;

-- The seeded catalog (migration 0005, one copy per tenant) gets icons that
-- say what it is; any other type keeps the default.
UPDATE leave_types SET icon = 'tree-palm' WHERE code = 'vacaciones';
UPDATE leave_types SET icon = 'briefcase' WHERE code = 'permiso';
UPDATE leave_types SET icon = 'stethoscope' WHERE code = 'enfermedad';

-- Names are unique per tenant regardless of case (archived types
-- included). Nothing could create types before this migration except
-- SQL, but should a tenant already hold two names that only differ in
-- case, every one after the first gets a numeric suffix so the index can
-- be built.
WITH ranked AS (
    SELECT id, name,
           row_number() OVER (PARTITION BY tenant_id, lower(name) ORDER BY code, id) AS n
    FROM leave_types
)
UPDATE leave_types lt
SET name = ranked.name || ' (' || ranked.n || ')'
FROM ranked
WHERE lt.id = ranked.id AND ranked.n > 1;

CREATE UNIQUE INDEX leave_types_tenant_name_ci_key ON leave_types (tenant_id, lower(name));
