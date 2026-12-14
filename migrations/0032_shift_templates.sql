-- Shift templates become a catalog RR.HH. maintains (S10 of
-- `odd/tasks/asistencia.md`, issue #65): name, start, end and colour, with
-- edit and archive from the admin console. Additive and safe on a
-- populated database and on an empty one.
--
-- `color` is a token name of the six semantic colours of the palette in
-- `style/tailwind.css` (brand, success, warning, danger, neutral, done), not a
-- free hex: the UI resolves the token to its classes. Every existing row
-- gets the default, so the CHECK holds for all of them.
--
-- `archived_at`: a template is archived, never deleted, because the
-- assignments that already point at it keep their shift (the roster and the
-- clock still read it). NULL means active.
--
-- `UNIQUE (tenant_id, id)` is the composite key the rest of the tables
-- carry, so a future child can point at a shift of its own company.
--
-- Names are unique per company regardless of case among the active
-- templates (an archived one no longer blocks its name: restoring it is
-- what checks the name again). Migration 0010 made `(tenant_id, name)`
-- unique case-sensitively, so a database could already hold two active
-- templates whose names differ only in case. Every one after the first (by
-- start time, then name, then id) is renamed "<name> (n)": n starts at its
-- rank and grows until the name is free in the company, ignoring case, and
-- the name is cut so the result keeps within 60 characters. Rows and their
-- assignments are untouched otherwise. The case-sensitive
-- `shifts_tenant_name_key` of 0010 is dropped: the partial index below
-- replaces it, and keeping it would still block an archived name.

ALTER TABLE shifts
    DROP CONSTRAINT shifts_tenant_name_key,
    ADD COLUMN color TEXT NOT NULL DEFAULT 'brand',
    ADD COLUMN archived_at TIMESTAMPTZ NULL,
    ADD CONSTRAINT shifts_color_check
        CHECK (color IN ('brand', 'success', 'warning', 'danger', 'neutral', 'done')),
    ADD CONSTRAINT shifts_tenant_id_id_key UNIQUE (tenant_id, id);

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
                   row_number() OVER (
                       PARTITION BY tenant_id, lower(name)
                       ORDER BY start_time, name, id
                   ) AS rank
            FROM shifts
            WHERE archived_at IS NULL
        ) ranked
        WHERE rank > 1
        ORDER BY tenant_id, lower(name), rank
    LOOP
        n := duplicate.rank;
        LOOP
            suffix := ' (' || n || ')';
            candidate := rtrim(left(duplicate.name, 60 - length(suffix))) || suffix;
            EXIT WHEN NOT EXISTS (
                SELECT 1 FROM shifts
                WHERE tenant_id = duplicate.tenant_id
                  AND archived_at IS NULL
                  AND lower(name) = lower(candidate)
            );
            n := n + 1;
        END LOOP;
        UPDATE shifts SET name = candidate WHERE id = duplicate.id;
    END LOOP;
END
$$;

CREATE UNIQUE INDEX shifts_tenant_active_name_ci_key
    ON shifts (tenant_id, lower(name))
    WHERE archived_at IS NULL;
