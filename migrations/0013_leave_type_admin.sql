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
-- SQL, but should a tenant already hold names that only differ in case,
-- every one after the first (by code) is renamed "<name> (n)": n starts at
-- its rank and grows until the name is free in the tenant, ignoring case,
-- and the name is cut so the result keeps within 60 characters. Rows and
-- the requests pointing at them are untouched otherwise.
DO $$
DECLARE
    duplicate RECORD;
    n INT;
    suffix TEXT;
    candidate TEXT;
BEGIN
    FOR duplicate IN
        SELECT id, tenant_id, name, rank
        FROM (
            SELECT id, tenant_id, name,
                   row_number() OVER (PARTITION BY tenant_id, lower(name) ORDER BY code, id) AS rank
            FROM leave_types
        ) ranked
        WHERE rank > 1
        ORDER BY tenant_id, lower(name), rank
    LOOP
        n := duplicate.rank;
        LOOP
            suffix := ' (' || n || ')';
            candidate := rtrim(left(duplicate.name, 60 - length(suffix))) || suffix;
            EXIT WHEN NOT EXISTS (
                SELECT 1 FROM leave_types
                WHERE tenant_id = duplicate.tenant_id AND lower(name) = lower(candidate)
            );
            n := n + 1;
        END LOOP;
        UPDATE leave_types SET name = candidate WHERE id = duplicate.id;
    END LOOP;
END
$$;

CREATE UNIQUE INDEX leave_types_tenant_name_ci_key ON leave_types (tenant_id, lower(name));
