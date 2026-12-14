-- Corrections asked by the person (S7 and S15 of `odd/tasks/asistencia.md`,
-- T7; L23: "el colaborador no edita sus propios marcajes: pide la
-- corrección y la aprueba su líder directo o RR.HH."). Additive and safe on
-- a populated database and on an empty one: no request exists yet and every
-- correction already recorded keeps `request_id` empty.
--
-- A request is about the punches of ONE day of the person who asks
-- (`employee_id`, the legajo of the user `requested_by`), with a mandatory
-- reason (1 to 250 characters once trimmed) and the changes of a correction
-- by authority (migration 0036), one row of `attendance_request_changes`
-- each, in order, up to 20 (`position`):
--   * `add`    — a new punch of `kind` at `new_time`;
--   * `retime` — the punch `punch_id` at `new_time`;
--   * `void`   — the punch `punch_id`, voided.
-- `new_time` is a time of `day`, or of the day after with `next_day` (a
-- night run's exit).
--
-- Its state goes from `pending` to exactly one of
--   * `approved`  — `decided_by` approved it (an optional note); the
--                   changes were applied as a correction whose record rows
--                   name the decider as author and this request in
--                   `attendance_corrections.request_id`;
--   * `rejected`  — `decided_by` rejected it, with the mandatory note;
--   * `cancelled` — the person who asked withdrew it (`decided_by` is them,
--                   no note);
-- with `decided_at`, and never again. One day of one person has at most one
-- pending request.
--
-- `(tenant_id, employee_id)`, `(tenant_id, requested_by)`,
-- `(tenant_id, decided_by)`, `(tenant_id, request_id)` and
-- `(tenant_id, punch_id)` point at rows of the same company. None of them
-- cascades, and triggers keep the history honest even against a direct
-- write: a request is never deleted and only its decision is ever written,
-- once; its changes are never updated nor deleted.

CREATE TABLE attendance_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    employee_id UUID NOT NULL,
    day DATE NOT NULL,
    reason TEXT NOT NULL,
    requested_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    decided_by UUID NULL,
    decided_at TIMESTAMPTZ NULL,
    decision_note TEXT NULL,
    CONSTRAINT attendance_requests_tenant_id_id_key UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id),
    FOREIGN KEY (tenant_id, requested_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, decided_by) REFERENCES users (tenant_id, id),
    CONSTRAINT attendance_requests_status_check
        CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')),
    CONSTRAINT attendance_requests_reason_check
        CHECK (char_length(btrim(reason)) BETWEEN 1 AND 250),
    CONSTRAINT attendance_requests_note_check
        CHECK (decision_note IS NULL OR char_length(btrim(decision_note)) BETWEEN 1 AND 250),
    -- What each state carries, and nothing else.
    CONSTRAINT attendance_requests_decision_check CHECK (
        (status = 'pending' AND decided_by IS NULL AND decided_at IS NULL
            AND decision_note IS NULL)
        OR (status = 'approved' AND decided_by IS NOT NULL AND decided_at IS NOT NULL)
        OR (status = 'rejected' AND decided_by IS NOT NULL AND decided_at IS NOT NULL
            AND decision_note IS NOT NULL)
        OR (status = 'cancelled' AND decided_by = requested_by AND decided_at IS NOT NULL
            AND decision_note IS NULL))
);

CREATE UNIQUE INDEX attendance_requests_one_pending_idx
    ON attendance_requests (tenant_id, employee_id, day) WHERE status = 'pending';

CREATE INDEX attendance_requests_status_idx
    ON attendance_requests (tenant_id, status, created_at);

CREATE TABLE attendance_request_changes (
    tenant_id UUID NOT NULL REFERENCES organizations(id),
    request_id UUID NOT NULL,
    position SMALLINT NOT NULL,
    action TEXT NOT NULL,
    kind TEXT NULL,
    punch_id UUID NULL,
    new_time TIME NULL,
    next_day BOOLEAN NOT NULL DEFAULT false,
    PRIMARY KEY (request_id, position),
    FOREIGN KEY (tenant_id, request_id) REFERENCES attendance_requests (tenant_id, id),
    FOREIGN KEY (tenant_id, punch_id) REFERENCES attendance_events (tenant_id, id),
    CONSTRAINT attendance_request_changes_position_check CHECK (position BETWEEN 1 AND 20),
    CONSTRAINT attendance_request_changes_action_check
        CHECK (action IN ('add', 'retime', 'void')),
    CONSTRAINT attendance_request_changes_kind_check
        CHECK (kind IS NULL OR kind IN ('in', 'out', 'pause', 'resume')),
    -- What each action carries, and nothing else.
    CONSTRAINT attendance_request_changes_values_check CHECK (
        (action = 'add' AND kind IS NOT NULL AND punch_id IS NULL AND new_time IS NOT NULL)
        OR (action = 'retime' AND kind IS NULL AND punch_id IS NOT NULL
            AND new_time IS NOT NULL)
        OR (action = 'void' AND kind IS NULL AND punch_id IS NOT NULL AND new_time IS NULL
            AND NOT next_day))
);

ALTER TABLE attendance_corrections
    ADD COLUMN request_id UUID NULL,
    ADD CONSTRAINT attendance_corrections_request_fkey
        FOREIGN KEY (tenant_id, request_id) REFERENCES attendance_requests (tenant_id, id);

CREATE FUNCTION attendance_requests_decided_once() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        RAISE EXCEPTION 'attendance requests are never deleted';
    END IF;
    IF OLD.status <> 'pending' OR NEW.status = 'pending'
       OR NEW.id <> OLD.id OR NEW.tenant_id <> OLD.tenant_id
       OR NEW.employee_id <> OLD.employee_id OR NEW.day <> OLD.day
       OR NEW.reason <> OLD.reason OR NEW.requested_by <> OLD.requested_by
       OR NEW.created_at <> OLD.created_at THEN
        RAISE EXCEPTION 'an attendance request is decided once and never rewritten';
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER attendance_requests_decided_once
    BEFORE UPDATE OR DELETE ON attendance_requests
    FOR EACH ROW EXECUTE FUNCTION attendance_requests_decided_once();

CREATE FUNCTION attendance_request_changes_immutable() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'the changes of an attendance request are never changed nor deleted';
END;
$$;

CREATE TRIGGER attendance_request_changes_immutable
    BEFORE UPDATE OR DELETE ON attendance_request_changes
    FOR EACH ROW EXECUTE FUNCTION attendance_request_changes_immutable();
