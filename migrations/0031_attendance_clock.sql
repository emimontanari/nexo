-- The Reloj of the attendance module (S1–S3 of `odd/tasks/asistencia.md`).
-- Additive and safe on a populated database and on an empty one.
--
-- S3: a shift is paused and resumed, so a mark is no longer only an entry
-- or an exit. The check of migration 0004 only accepted `in` and `out`;
-- the widened one accepts the two pause kinds and every row already
-- written still conforms, so no `NOT VALID` is needed. The kinds are the
-- four the screen shows: Entrada (`in`), Salida (`out`), Pausa (`pause`)
-- and Regreso (`resume`).
--
-- Where a mark was made (Presencial / Trabajo remoto, shown in the
-- reference): nullable, because nothing asks it yet and NULL means "not
-- known", which shows nothing. `office` and `remote` are the two values
-- the line names.
--
-- The month history reads one person's marks of a month by instant and
-- the clock reads the ones of the open shift: both filter by tenant and
-- employee and order by time, which is what this index serves (the old
-- `attendance_employee_idx` led by `employee_id` alone and could not be
-- used by a query that also filters the tenant).
--
-- One open shift per person is enforced by the server under an advisory
-- lock (`attendance::ssr::lock_clock`), not by an index: an open shift is
-- the absence of a later `out`, which no unique index can express without
-- a second table.

ALTER TABLE attendance_events DROP CONSTRAINT attendance_events_kind_check;

ALTER TABLE attendance_events
    ADD CONSTRAINT attendance_events_kind_check
    CHECK (kind IN ('in', 'out', 'pause', 'resume'));

ALTER TABLE attendance_events
    ADD COLUMN workplace TEXT NULL,
    ADD CONSTRAINT attendance_events_workplace_check
        CHECK (workplace IN ('office', 'remote'));

CREATE INDEX attendance_tenant_employee_time_idx
    ON attendance_events (tenant_id, employee_id, event_time);
