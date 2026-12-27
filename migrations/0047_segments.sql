-- Segmentación: the axes a company groups its people by, their values and
-- the value of each person (T3 of `odd/tasks/segmentacion.md`, issue #101;
-- S1, S3, S4 and S8).
--
-- Only the company's OWN axes live here. The three of the system are not
-- copied: Área stays in `departments` (`employees.department_id`), Puesto
-- in `positions` (`employees.position_id`) and Sede in `locations`
-- (`employees.location_id`), each with its own screen and rules, and the
-- application reads both kinds as one list (`src/segments.rs`). One source
-- of truth: a copy would have to follow every rename, deletion and legajo
-- edit, and could be wrong.
--
-- Additive: three empty tables, on a populated database and on an empty
-- one; no existing row changes.
--
--   * `segment_axes`: name (unique in its company ignoring case, and never
--     the name of an axis of the system), who sees a person's value of it
--     (`todos`; `propia_y_admin`, the person and administrators;
--     `solo_admin`) and its place in the list. The order is `position`,
--     never a date.
--
--   * `segment_values`: name (unique in its axis ignoring case, archived
--     ones included: both show side by side), its place, and `archived_at`
--     (S8): an archived value is not offered for new people nor new
--     audiences, and still shows where it is used. NULL is offered.
--
--   * `employee_segments`: the value a person has in an axis. The primary
--     key is the person and the axis, so there is at most one (S4)
--     whatever writes it.
--
-- Every key carries the company, so an axis, a value and a person of two
-- companies can never meet; the value's key carries its axis too, so a
-- row cannot name a value of another axis. Nothing cascades from an axis,
-- a value or a person: the server refuses first, with the reason. (Like
-- every table, all go with their company.)

CREATE TABLE segment_axes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    visibility TEXT NOT NULL,
    position INT NOT NULL,
    CONSTRAINT segment_axes_tenant_id_id_key UNIQUE (tenant_id, id),
    CONSTRAINT segment_axes_position_key UNIQUE (tenant_id, position),
    CONSTRAINT segment_axes_name_check
        CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 60),
    CONSTRAINT segment_axes_not_system_check
        CHECK (lower(name) NOT IN ('área', 'puesto', 'sede')),
    CONSTRAINT segment_axes_visibility_check
        CHECK (visibility IN ('todos', 'propia_y_admin', 'solo_admin'))
);

CREATE UNIQUE INDEX segment_axes_tenant_name_ci_key ON segment_axes (tenant_id, lower(name));

CREATE TABLE segment_values (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    axis_id UUID NOT NULL,
    name TEXT NOT NULL,
    position INT NOT NULL,
    archived_at TIMESTAMPTZ NULL,
    CONSTRAINT segment_values_tenant_axis_id_key UNIQUE (tenant_id, axis_id, id),
    CONSTRAINT segment_values_position_key UNIQUE (tenant_id, axis_id, position),
    CONSTRAINT segment_values_axis_fk
        FOREIGN KEY (tenant_id, axis_id) REFERENCES segment_axes (tenant_id, id),
    CONSTRAINT segment_values_name_check
        CHECK (name = btrim(name) AND char_length(name) BETWEEN 1 AND 60)
);

CREATE UNIQUE INDEX segment_values_axis_name_ci_key
    ON segment_values (tenant_id, axis_id, lower(name));

CREATE TABLE employee_segments (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    employee_id UUID NOT NULL,
    axis_id UUID NOT NULL,
    value_id UUID NOT NULL,
    PRIMARY KEY (tenant_id, employee_id, axis_id),
    CONSTRAINT employee_segments_employee_fk
        FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id),
    CONSTRAINT employee_segments_value_fk
        FOREIGN KEY (tenant_id, axis_id, value_id)
        REFERENCES segment_values (tenant_id, axis_id, id)
);

CREATE INDEX employee_segments_value_idx ON employee_segments (tenant_id, axis_id, value_id);
