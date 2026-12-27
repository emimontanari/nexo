-- Sedes (S3 of `odd/tasks/segmentacion.md`, T2; issue #101): the sede of a
-- legajo stops being free text and becomes an entry of a catalogue of its
-- company, the way 0041 did it for positions, so it can be an axis of the
-- segmentation.
--
-- Additive and safe on a populated database and on an empty one:
--
--   * `locations`: the catalogue, per company. A name is unique in its
--     company ignoring case (the index below), never blank, without
--     surrounding blanks; the application also collapses inner runs of
--     blanks and caps a new or renamed name at 60 characters (a name that
--     came from the legajos keeps its length). The optional description
--     holds up to 100 characters.
--
--   * `employees.location_id`: the sede of a legajo, through the composite
--     key `(tenant_id, location_id)`, so a legajo can never point at
--     another company's sede. NULL is "sin sede". A sede somebody has
--     cannot be deleted (no cascade): the server refuses it first and says
--     why.
--
-- `employees.location` stays as the text every existing screen reads:
-- whatever writes `location_id` writes the sede's name there too, in the
-- same statement, and a rename rewrites it for everybody who has the sede,
-- in the same transaction.
--
-- Backfill: one sede per company for each distinct sede written in its
-- legajos, compared after collapsing every run of blanks to one space,
-- trimming, and ignoring case: "Rosario", " rosario " and "ROSARIO" are one
-- sede. Its name is the spelling (so normalized) the most legajos of the
-- company use; on a tie, the first one in byte order (capitals before
-- lower case, so "Rosario" over "rosario"). Every legajo is linked to its
-- sede and its `location` text becomes that name; a text that only differed
-- in case or blanks is rewritten, any other is left exactly as it was. A
-- legajo whose sede is blank has none: its text becomes NULL, as one that
-- never had it.

CREATE TABLE locations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT locations_tenant_id_id_key UNIQUE (tenant_id, id),
    CONSTRAINT locations_name_check CHECK (name <> '' AND name = btrim(name)),
    CONSTRAINT locations_description_length_check
        CHECK (description IS NULL OR char_length(description) BETWEEN 1 AND 100)
);

CREATE UNIQUE INDEX locations_tenant_name_ci_key ON locations (tenant_id, lower(name));

ALTER TABLE employees
    ADD COLUMN location_id UUID NULL,
    ADD CONSTRAINT employees_location_fk
        FOREIGN KEY (tenant_id, location_id) REFERENCES locations (tenant_id, id);

CREATE INDEX employees_location_idx ON employees (tenant_id, location_id);

-- One sede per company and normalized spelling, ignoring case.
INSERT INTO locations (tenant_id, name)
SELECT DISTINCT ON (tenant_id, lower(spelling)) tenant_id, spelling
FROM (
    SELECT tenant_id, btrim(regexp_replace(location, '\s+', ' ', 'g')) AS spelling, count(*) AS uses
    FROM employees
    WHERE location IS NOT NULL
    GROUP BY 1, 2
) spellings
WHERE spelling <> ''
ORDER BY tenant_id, lower(spelling), uses DESC, spelling COLLATE "C";

-- Every legajo to its sede, with the sede's name as its text.
UPDATE employees e
SET location_id = l.id,
    location = l.name
FROM locations l
WHERE l.tenant_id = e.tenant_id
  AND lower(l.name) = lower(btrim(regexp_replace(e.location, '\s+', ' ', 'g')));

-- A blank text is no sede.
UPDATE employees
SET location = NULL
WHERE location IS NOT NULL AND location_id IS NULL;
