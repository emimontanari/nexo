-- Áreas y puestos (S5 of `odd/tasks/usuarios-roles-ajustes.md`, T5; issue
-- #104): "ABM de áreas y tabla de puestos que normaliza el texto libre del
-- legajo". By the user's decision of 14/12, Nexo keeps only the position a
-- person has today: a catalogue of positions per company and one current
-- position per legajo, no history.
--
-- Additive and safe on a populated database and on an empty one:
--
--   * `departments.description`: the optional description the área form
--     shows (up to 100 characters), empty for every existing área.
--
--   * `positions`: the catalogue, per company. A name is unique in its
--     company ignoring case (the index below), never blank, without
--     surrounding blanks; the application also collapses inner runs of
--     blanks and caps a new or renamed name at 60 characters (a name that
--     came from the legajos keeps its length). The optional description
--     holds up to 100 characters.
--
--   * `employees.position_id`: the current position of a legajo, through
--     the composite key `(tenant_id, position_id)`, so a legajo can never
--     point at another company's position. NULL is "sin puesto". A position
--     somebody has cannot be deleted (no cascade): the server refuses it
--     first and says why.
--
-- `employees.position` stays as the text every existing screen, filter and
-- export reads: whatever writes `position_id` writes the position's name
-- there too, in the same statement, and a rename rewrites it for everybody
-- who has the position, in the same transaction.
--
-- Backfill: one position per company for each distinct position written in
-- its legajos, compared after collapsing every run of blanks to one space,
-- trimming, and ignoring case: "Analista", " analista " and "ANALISTA"
-- are one position. Its name is the spelling (so normalized) the most
-- legajos of the company use; on a tie, the first one in byte order
-- (capitals before lower case, so "Analista" over "analista"). Every legajo
-- is linked to its position and its `position` text becomes that name; a
-- text that only differed in case or blanks is rewritten, any other is left
-- exactly as it was. A legajo whose position is blank stays without one.

ALTER TABLE departments
    ADD COLUMN description TEXT NULL,
    ADD CONSTRAINT departments_description_length_check
        CHECK (description IS NULL OR char_length(description) BETWEEN 1 AND 100);

CREATE TABLE positions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT positions_tenant_id_id_key UNIQUE (tenant_id, id),
    CONSTRAINT positions_name_check CHECK (name <> '' AND name = btrim(name)),
    CONSTRAINT positions_description_length_check
        CHECK (description IS NULL OR char_length(description) BETWEEN 1 AND 100)
);

CREATE UNIQUE INDEX positions_tenant_name_ci_key ON positions (tenant_id, lower(name));

ALTER TABLE employees
    ADD COLUMN position_id UUID NULL,
    ADD CONSTRAINT employees_position_fk
        FOREIGN KEY (tenant_id, position_id) REFERENCES positions (tenant_id, id);

CREATE INDEX employees_position_idx ON employees (tenant_id, position_id);

-- One position per company and normalized spelling, ignoring case.
INSERT INTO positions (tenant_id, name)
SELECT DISTINCT ON (tenant_id, lower(spelling)) tenant_id, spelling
FROM (
    SELECT tenant_id, btrim(regexp_replace(position, '\s+', ' ', 'g')) AS spelling, count(*) AS uses
    FROM employees
    GROUP BY 1, 2
) spellings
WHERE spelling <> ''
ORDER BY tenant_id, lower(spelling), uses DESC, spelling COLLATE "C";

-- Every legajo to its position, with the position's name as its text.
UPDATE employees e
SET position_id = p.id,
    position = p.name
FROM positions p
WHERE p.tenant_id = e.tenant_id
  AND lower(p.name) = lower(btrim(regexp_replace(e.position, '\s+', ' ', 'g')));
