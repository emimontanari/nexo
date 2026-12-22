-- Shift patterns ("Plantillas de turnos", S13 and S14 of
-- `odd/tasks/asistencia.md`, T4b): a named cycle of N days where every day is
-- one of the company's shifts or a rest day, so a fixed schedule ("lunes a
-- viernes de 8 a 17") is written down once instead of week by week.
-- Additive and safe on a populated database and on an empty one: nothing
-- existing changes and both tables start empty.
--
-- A pattern is a name (up to 60 characters), an optional description (up to
-- 250) and its ordered days. It is archived, never deleted, when something
-- points at it; NULL `archived_at` means active, and only an active pattern
-- holds its name in the company, ignoring case (the partial index below), so
-- archiving one frees its name and an archived name can be taken again.
--
-- A day points at a shift only through the composite key `(tenant_id,
-- shift_id)` that migration 0033 added to `shifts`: a day can never use
-- another company's shift. `shift_id` NULL is the rest day, the other kind
-- of day the cycle has. Deleting the pattern deletes its days; a shift a
-- pattern still uses cannot be deleted (the server archives it instead, like
-- a shift an assignment points at).
--
-- The day count is the number of rows of a pattern, and `position` is unique
-- and between 1 and 31: a cycle is at most one calendar month long, which
-- covers every rotation the reference offers (7, 14, 21, 28) with room to
-- spare and stays a cycle somebody can read at a glance.

CREATE TABLE shift_patterns (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    archived_at TIMESTAMPTZ NULL,
    CONSTRAINT shift_patterns_tenant_id_id_key UNIQUE (tenant_id, id),
    CONSTRAINT shift_patterns_name_length_check
        CHECK (char_length(name) BETWEEN 1 AND 60),
    CONSTRAINT shift_patterns_description_length_check
        CHECK (char_length(description) <= 250)
);

CREATE UNIQUE INDEX shift_patterns_tenant_active_name_ci_key
    ON shift_patterns (tenant_id, lower(name))
    WHERE archived_at IS NULL;

CREATE TABLE shift_pattern_days (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    pattern_id UUID NOT NULL,
    position INT NOT NULL,
    shift_id UUID NULL,
    PRIMARY KEY (tenant_id, pattern_id, position),
    FOREIGN KEY (tenant_id, pattern_id)
        REFERENCES shift_patterns (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, shift_id)
        REFERENCES shifts (tenant_id, id),
    CONSTRAINT shift_pattern_days_position_check
        CHECK (position BETWEEN 1 AND 31)
);

CREATE INDEX shift_pattern_days_shift_idx
    ON shift_pattern_days (tenant_id, shift_id);
