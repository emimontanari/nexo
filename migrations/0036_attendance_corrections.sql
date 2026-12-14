-- Corrections of punches by authority (S7 and S15 of
-- `odd/tasks/asistencia.md`, T7; L23: "se aplica pero tiene que quedar
-- registrado siempre pensando en algun fraude o algo"). Additive and safe
-- on a populated database and on an empty one: every existing punch stays
-- effective and the record starts empty.
--
-- A punch is never deleted nor rewritten in place. RR.HH., or the direct
-- leader of the person, corrects a day by
--   * adding a punch (a new row of `attendance_events`);
--   * changing the time of one: the punch is voided and a new one, of the
--     same kind and place, is added at the new time;
--   * voiding one: `voided_at` is set, once, and the row stays stored.
-- Every reader of the clock (the Reloj, the top bar's chip, the time
-- control and the timesheet) reads only the effective punches
-- (`voided_at IS NULL`); the day editor also lists the voided ones, as
-- voided.
--
-- Every such change is one row of `attendance_corrections`: who made it
-- (`author_id`, a user of the same company), when (`created_at`), the
-- mandatory reason (1 to 250 characters once trimmed), the day of the
-- person it corrects, and the previous and new values (`previous_at` /
-- `new_at`, with the punch's `kind`):
--   * `add`    — `punch_id` is the new punch; no previous value;
--   * `retime` — `punch_id` is the voided punch and `replacement_id` the
--                new one; both values;
--   * `void`   — `punch_id` is the voided punch; no new value.
--
-- `(tenant_id, employee_id)`, `(tenant_id, punch_id)`,
-- `(tenant_id, replacement_id)` and `(tenant_id, author_id)` point at rows
-- of the same company, so no correction names another company's legajo,
-- punch or user (punches and users get the UNIQUE (tenant_id, id) those
-- keys need; it holds for every existing row since `id` is the primary
-- key). None of them cascades: the record outlives nothing it names.
--
-- Two triggers keep the history honest even against a direct write: a
-- punch can only go from effective to voided (any other UPDATE and every
-- DELETE are refused), and a correction is never updated or deleted.

ALTER TABLE attendance_events
    ADD COLUMN voided_at TIMESTAMPTZ NULL,
    ADD CONSTRAINT attendance_events_tenant_id_id_key UNIQUE (tenant_id, id);

CREATE TABLE attendance_corrections (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    employee_id UUID NOT NULL,
    day DATE NOT NULL,
    action TEXT NOT NULL,
    kind TEXT NOT NULL,
    punch_id UUID NOT NULL,
    replacement_id UUID NULL,
    previous_at TIMESTAMPTZ NULL,
    new_at TIMESTAMPTZ NULL,
    reason TEXT NOT NULL,
    author_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id),
    FOREIGN KEY (tenant_id, punch_id) REFERENCES attendance_events (tenant_id, id),
    FOREIGN KEY (tenant_id, replacement_id) REFERENCES attendance_events (tenant_id, id),
    FOREIGN KEY (tenant_id, author_id) REFERENCES users (tenant_id, id),
    CONSTRAINT attendance_corrections_action_check
        CHECK (action IN ('add', 'retime', 'void')),
    CONSTRAINT attendance_corrections_kind_check
        CHECK (kind IN ('in', 'out', 'pause', 'resume')),
    CONSTRAINT attendance_corrections_reason_check
        CHECK (char_length(btrim(reason)) BETWEEN 1 AND 250),
    -- What each action carries, and nothing else.
    CONSTRAINT attendance_corrections_values_check CHECK (
        (action = 'add' AND previous_at IS NULL AND new_at IS NOT NULL
            AND replacement_id IS NULL)
        OR (action = 'retime' AND previous_at IS NOT NULL AND new_at IS NOT NULL
            AND replacement_id IS NOT NULL)
        OR (action = 'void' AND previous_at IS NOT NULL AND new_at IS NULL
            AND replacement_id IS NULL))
);

CREATE INDEX attendance_corrections_day_idx
    ON attendance_corrections (tenant_id, employee_id, day, created_at);

CREATE FUNCTION attendance_events_append_only() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'attendance punches are never deleted';
    END IF;
    IF OLD.voided_at IS NOT NULL OR NEW.voided_at IS NULL
       OR NEW.id <> OLD.id OR NEW.tenant_id <> OLD.tenant_id
       OR NEW.employee_id <> OLD.employee_id OR NEW.event_time <> OLD.event_time
       OR NEW.kind <> OLD.kind OR NEW.workplace IS DISTINCT FROM OLD.workplace THEN
        RAISE EXCEPTION 'an attendance punch can only be voided, once';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER attendance_events_append_only
    BEFORE UPDATE OR DELETE ON attendance_events
    FOR EACH ROW EXECUTE FUNCTION attendance_events_append_only();

CREATE FUNCTION attendance_corrections_immutable() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'attendance corrections are never changed nor deleted';
END;
$$;

CREATE TRIGGER attendance_corrections_immutable
    BEFORE UPDATE OR DELETE ON attendance_corrections
    FOR EACH ROW EXECUTE FUNCTION attendance_corrections_immutable();
