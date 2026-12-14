-- A shift of the "Repositorio de turnos" (S14 of `odd/tasks/asistencia.md`,
-- T4a) carries an optional description and one or more time ranges (a
-- split shift: 09:00–13:00 and 14:00–18:00). Additive and safe on a
-- populated database and on an empty one: every existing row keeps its
-- columns as they were and gets an empty description.
--
-- One source of truth per range: the first range of a shift stays where it
-- always was, `shifts.start_time` / `shifts.end_time` (position 1), so
-- every row written before keeps meaning exactly what it meant. Only the
-- second and later ranges live in `shift_ranges`, by `position` (2, 3, …).
-- No range is stored twice; the readers take the row's range followed by
-- its extra ones (`turnos::server::ssr::RANGES_OF_S`).
--
-- An extra range is never empty (its end differs from its start): the
-- server refuses that on every range, and only the legacy rest-day marker
-- of 0006 (00:00–00:00, on the row itself) predates the rule. That the
-- ranges of a shift do not overlap is checked by the server under the
-- per-tenant catalog lock.
--
-- `(tenant_id, shift_id)` points at the shift of the same company (the
-- composite key 0032 added), so a range can never belong to a shift of
-- another tenant; deleting a shift deletes its ranges.

ALTER TABLE shifts
    ADD COLUMN description TEXT NOT NULL DEFAULT '',
    ADD CONSTRAINT shifts_description_length_check
        CHECK (char_length(description) <= 250);

CREATE TABLE shift_ranges (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    shift_id UUID NOT NULL,
    position INT NOT NULL,
    start_time TIME NOT NULL,
    end_time TIME NOT NULL,
    PRIMARY KEY (tenant_id, shift_id, position),
    FOREIGN KEY (tenant_id, shift_id)
        REFERENCES shifts (tenant_id, id) ON DELETE CASCADE,
    CONSTRAINT shift_ranges_position_check CHECK (position >= 2),
    CONSTRAINT shift_ranges_not_empty_check CHECK (start_time <> end_time)
);
