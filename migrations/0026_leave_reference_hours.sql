-- The reference leave-type catalog, a unit per type and the hours bank
-- (S1-S3 of `odd/tasks/licencias-referencia.md`). Additive on a populated
-- database and on an empty one: existing requests keep their type and
-- their rule, and every company keeps its own catalog (the rule of the
-- seed is stated above `nexo_seed_leave_types` below).
--
-- A type is requested in days or in hours (`unit`); an hours request stores
-- its total `hours` (1..=999) next to its dates, so a day type never has
-- one. `hours` is NULL on every row written before this migration and on
-- every day request, which is what the column means.

ALTER TABLE leave_types
    ADD COLUMN unit TEXT NOT NULL DEFAULT 'days'
        CHECK (unit IN ('days', 'hours'));

ALTER TABLE leave_requests
    ADD COLUMN hours INTEGER CHECK (hours BETWEEN 1 AND 999);

-- The hours bank is activated per company (S3), off until an admin says
-- otherwise. Without a row it is off, as the law's defaults are.
CREATE TABLE leave_hours_bank_policy (
    tenant_id UUID PRIMARY KEY REFERENCES organizations(id) ON DELETE CASCADE,
    enabled BOOLEAN NOT NULL DEFAULT FALSE
);

-- Every person's bank, in minutes (0 until RR.HH. loads extra hours).
CREATE TABLE employee_hours_bank (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL,
    balance_minutes INTEGER NOT NULL DEFAULT 0 CHECK (balance_minutes >= 0),
    PRIMARY KEY (tenant_id, employee_id),
    FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id) ON DELETE CASCADE
);

-- The extra hours RR.HH. loads for a person: what feeds the bank. Minutes
-- are positive; the reason is what the movement list shows.
CREATE TABLE hours_extra_entries (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL,
    minutes INTEGER NOT NULL CHECK (minutes > 0),
    reason TEXT NOT NULL CHECK (char_length(btrim(reason)) BETWEEN 1 AND 200),
    created_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX hours_extra_entries_by_person
    ON hours_extra_entries (tenant_id, employee_id, created_at DESC);

-- The reference catalog (S1): the eight types of the product this copies,
-- each with its own icon, and the two of `unit`. The seed only ever adds:
-- a reference type is inserted when the company has neither its code nor
-- its name (ignoring case, the unique rule of names), so it never
-- duplicates, renames or fails on a name collision. A type the company
-- already has keeps its name, rule (`deducts_balance`), icon, unit and
-- archive exactly as they are, whoever wrote it.
--
-- The one exception is the old base catalog of 0005, which only the demo
-- company ever received (0010 moved it there; no other company got a
-- seed before this migration): a row of the demo company still exactly as
-- 0005 and 0013 wrote it (same code, name, rule and icon, not archived) is
-- untouched seed, not the company's own, and follows the reference:
-- "Enfermedad" becomes "Licencia por Enfermedad" (unless another type
-- already has that name) and "Permiso especial" is archived, never
-- deleted, so its requests keep their name. Neither changes its rule, and
-- "Vacaciones" is already the reference one. Any edit to those rows makes
-- them the company's own, and they are left alone.
CREATE FUNCTION nexo_seed_leave_types(company UUID)
RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO leave_types (tenant_id, code, name, deducts_balance, icon, unit)
    SELECT company, v.code, v.name, v.deducts_balance, v.icon, v.unit
    FROM (VALUES
        ('vacaciones', 'Vacaciones', TRUE, 'tree-palm', 'days'),
        ('cumpleanos', 'Día de Cumpleaños', TRUE, 'cake', 'days'),
        ('estudio', 'Días de estudio', TRUE, 'graduation-cap', 'days'),
        ('enfermedad', 'Licencia por Enfermedad', FALSE, 'stethoscope', 'days'),
        ('maternidad', 'Licencia por maternidad', FALSE, 'baby', 'days'),
        ('paternidad', 'Licencia por Paternidad', FALSE, 'baby', 'days'),
        ('excedencia', 'Licencia por Excedencia', FALSE, 'briefcase', 'days'),
        ('bolsa_horas', 'Bolsa de horas', FALSE, 'clock', 'hours')
    ) AS v(code, name, deducts_balance, icon, unit)
    WHERE NOT EXISTS (
        SELECT 1 FROM leave_types lt
        WHERE lt.tenant_id = company
          AND (lt.code = v.code OR lower(lt.name) = lower(v.name))
    )
    ON CONFLICT DO NOTHING;

    IF company <> '6e65786f-0000-4000-8000-000000000001' THEN
        RETURN;
    END IF;

    UPDATE leave_types lt
       SET name = 'Licencia por Enfermedad'
     WHERE lt.tenant_id = company AND lt.code = 'enfermedad'
       AND lt.name = 'Enfermedad' AND NOT lt.deducts_balance
       AND lt.icon = 'stethoscope' AND lt.unit = 'days' AND lt.archived_at IS NULL
       AND NOT EXISTS (
           SELECT 1 FROM leave_types other
           WHERE other.tenant_id = lt.tenant_id
             AND other.id <> lt.id
             AND lower(other.name) = lower('Licencia por Enfermedad'));

    UPDATE leave_types
       SET archived_at = now()
     WHERE tenant_id = company AND code = 'permiso'
       AND name = 'Permiso especial' AND NOT deducts_balance
       AND icon = 'briefcase' AND unit = 'days' AND archived_at IS NULL;
END
$$;

-- Every new company starts with the catalog, whatever path creates it.
CREATE FUNCTION nexo_seed_new_company_leave_types()
RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM nexo_seed_leave_types(NEW.id);
    RETURN NEW;
END
$$;

CREATE TRIGGER organizations_seed_leave_types
    AFTER INSERT ON organizations
    FOR EACH ROW EXECUTE FUNCTION nexo_seed_new_company_leave_types();

-- And so does every existing one.
SELECT nexo_seed_leave_types(id) FROM organizations;
