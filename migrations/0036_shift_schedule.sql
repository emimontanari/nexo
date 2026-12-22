-- The schedule of a person (S9, S11, S13 and S14 of
-- `odd/tasks/asistencia.md`, T5a): what they work on one date, kept in one
-- place and stored as RULES, never as a row per day. Additive and safe on a
-- populated database and on an empty one: nothing existing changes and both
-- tables start empty.
--
-- A manual entry (`shift_entry_rules`) says what happens on a date:
--   * `shift` — that one of the company's shifts is worked (`shift_id`);
--   * `rest` — a rest day;
--   * `empty` — nothing, which is how a day a shift pattern would fill is
--     taken back.
-- It starts on `start_date` and, when `frequency` is not `once`, comes back
-- every `frequency` (`daily`, `weekly` on the same weekday). `until_date`
-- NULL means it never ends ("Terminar repetición: Nunca"); for `once` it is
-- always NULL, since a single day has nothing to end. `include_holidays`
-- decides whether the day lands on a company holiday too: when it is off,
-- the occurrence is skipped there (`company_holidays`, migration 0018).
--
-- A pattern assignment (`shift_pattern_assignments`) gives somebody a cycle
-- of the "Plantillas de turnos" (migration 0035) from `start_date`: day 1 of
-- the cycle falls on the start date, day 2 on the next one and so on.
-- `repeat_cycle` on means the cycle starts again when it ends (the fixed
-- schedule: a 7-day cycle repeated); off, only one cycle is assigned.
-- `until_date` NULL means no end, `include_holidays` as above.
--
-- Precedence, resolved in ONE place (`turnos::schedule`): a manual entry for
-- the date wins, then the pattern assignments covering it, then nothing. A
-- day with no assignment at all stays empty.
--
-- Publishing (S11): everything written here is a DRAFT — `published_at`
-- NULL — and becomes visible to the person only when published, in one
-- batch or one change at a time. A published row is never changed in
-- place, so the person keeps seeing it until the change is published:
--   * editing it writes a draft copy that `replaces_id` points at it, which
--     RR.HH. sees instead of it;
--   * deleting it writes a draft that `removes` it (the same copy, flagged).
-- Publishing such a draft retires the row it replaces (and a removal goes
-- with it); discarding a draft deletes only the draft, so the published row
-- is what everybody sees again. A published row has at most one pending
-- draft, and only a draft replaces anything. Every draft is one pending
-- change ("Publicar (n)"), counted for the people the reader sees.
--
-- `(tenant_id, employee_id)` points at a legajo of the same company, and
-- `(tenant_id, shift_id)` / `(tenant_id, pattern_id)` at its own shift and
-- pattern: no row can name another company's. Deleting a legajo deletes
-- their schedule. A shift or a pattern an assignment points at cannot be
-- deleted (the server archives them instead, like a shift an assignment of
-- migration 0004 does), so nobody's schedule is lost by accident.
--
-- The older `shift_assignments` of migration 0004 (one row per employee and
-- date) stays where it is and keeps being written by the legacy assign form
-- of `/panel/turnos`. The schedule reads those rows as published manual
-- shift entries, so the old grid, the clock and the new grid tell the same
-- story until the legacy grid is replaced.

CREATE TABLE shift_entry_rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL,
    start_date DATE NOT NULL,
    kind TEXT NOT NULL,
    shift_id UUID NULL,
    frequency TEXT NOT NULL DEFAULT 'once',
    until_date DATE NULL,
    include_holidays BOOLEAN NOT NULL DEFAULT true,
    published_at TIMESTAMPTZ NULL,
    replaces_id UUID NULL,
    removes BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT shift_entry_rules_tenant_id_id_key UNIQUE (tenant_id, id),
    -- One pending draft per published row; it goes with that row.
    CONSTRAINT shift_entry_rules_replaces_key UNIQUE (tenant_id, replaces_id),
    FOREIGN KEY (tenant_id, replaces_id)
        REFERENCES shift_entry_rules (tenant_id, id) ON DELETE CASCADE,
    -- Only a draft replaces a row, and only a replacing draft removes it.
    CONSTRAINT shift_entry_rules_replaces_check
        CHECK (replaces_id IS NULL OR published_at IS NULL),
    CONSTRAINT shift_entry_rules_removes_check
        CHECK (NOT removes OR replaces_id IS NOT NULL),
    FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, shift_id)
        REFERENCES shifts (tenant_id, id),
    CONSTRAINT shift_entry_rules_kind_check
        CHECK (kind IN ('shift', 'rest', 'empty')),
    -- A shift entry names its shift and the other two kinds name none.
    CONSTRAINT shift_entry_rules_shift_check
        CHECK ((kind = 'shift') = (shift_id IS NOT NULL)),
    CONSTRAINT shift_entry_rules_frequency_check
        CHECK (frequency IN ('once', 'daily', 'weekly')),
    -- A single day has no repetition to end.
    CONSTRAINT shift_entry_rules_until_check
        CHECK (until_date IS NULL
               OR (frequency <> 'once' AND until_date >= start_date))
);

CREATE INDEX shift_entry_rules_employee_idx
    ON shift_entry_rules (tenant_id, employee_id, start_date);

CREATE INDEX shift_entry_rules_draft_idx
    ON shift_entry_rules (tenant_id)
    WHERE published_at IS NULL;

CREATE TABLE shift_pattern_assignments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL,
    pattern_id UUID NOT NULL,
    start_date DATE NOT NULL,
    repeat_cycle BOOLEAN NOT NULL DEFAULT true,
    until_date DATE NULL,
    include_holidays BOOLEAN NOT NULL DEFAULT false,
    published_at TIMESTAMPTZ NULL,
    replaces_id UUID NULL,
    removes BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT shift_pattern_assignments_tenant_id_id_key UNIQUE (tenant_id, id),
    -- One pending draft per published row; it goes with that row.
    CONSTRAINT shift_pattern_assignments_replaces_key UNIQUE (tenant_id, replaces_id),
    FOREIGN KEY (tenant_id, replaces_id)
        REFERENCES shift_pattern_assignments (tenant_id, id) ON DELETE CASCADE,
    -- Only a draft replaces a row, and only a replacing draft removes it.
    CONSTRAINT shift_pattern_assignments_replaces_check
        CHECK (replaces_id IS NULL OR published_at IS NULL),
    CONSTRAINT shift_pattern_assignments_removes_check
        CHECK (NOT removes OR replaces_id IS NOT NULL),
    FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, pattern_id)
        REFERENCES shift_patterns (tenant_id, id),
    CONSTRAINT shift_pattern_assignments_until_check
        CHECK (until_date IS NULL OR until_date >= start_date)
);

CREATE INDEX shift_pattern_assignments_employee_idx
    ON shift_pattern_assignments (tenant_id, employee_id, start_date);

CREATE INDEX shift_pattern_assignments_draft_idx
    ON shift_pattern_assignments (tenant_id)
    WHERE published_at IS NULL;

CREATE INDEX shift_pattern_assignments_pattern_idx
    ON shift_pattern_assignments (tenant_id, pattern_id);
