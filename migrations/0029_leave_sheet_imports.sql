-- The trail of every confirmed sheet ("Planillas", S9 of
-- odd/tasks/vacaciones-cierre.md): who imported which sheet and when, and
-- what each written row changed, so an import can be reconstructed. The
-- policy change log keeps its one summary entry per import; these tables
-- hold the detail. Additive: both start empty.
--
-- Rows name people, requests and authors of the same company: the
-- composite foreign keys make the database refuse one of another company.
-- Like `leave_requests`, they do not cascade from employees, users or
-- requests: deleting one that an import names is refused, so the history
-- is never erased. Only deleting the company removes it.

ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_tenant_id_id_key UNIQUE (tenant_id, id);

CREATE TABLE leave_sheet_imports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    -- Stable newest-first order when two imports share `imported_at`.
    seq BIGINT GENERATED ALWAYS AS IDENTITY,
    kind TEXT NOT NULL CHECK (kind IN ('balances', 'absences')),
    imported_by UUID NOT NULL,
    imported_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    row_count INTEGER NOT NULL CHECK (row_count > 0),
    CONSTRAINT leave_sheet_imports_tenant_id_id_key UNIQUE (tenant_id, id),
    FOREIGN KEY (tenant_id, imported_by) REFERENCES users (tenant_id, id)
);

CREATE INDEX leave_sheet_imports_latest
    ON leave_sheet_imports (tenant_id, imported_at DESC, seq DESC);

-- One written row: the old and new opening balance of a balances sheet,
-- or the type (its name when imported), the dates and the request created
-- by an absences sheet.
CREATE TABLE leave_sheet_import_rows (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    import_id UUID NOT NULL,
    line INTEGER NOT NULL CHECK (line > 0),
    employee_id UUID NOT NULL,
    old_days INTEGER NULL,
    new_days INTEGER NULL,
    leave_request_id UUID NULL,
    leave_type_name TEXT NULL,
    start_date DATE NULL,
    end_date DATE NULL,
    CONSTRAINT leave_sheet_import_rows_detail CHECK (
        (old_days IS NOT NULL AND new_days IS NOT NULL
            AND leave_request_id IS NULL AND leave_type_name IS NULL
            AND start_date IS NULL AND end_date IS NULL)
        OR (old_days IS NULL AND new_days IS NULL
            AND leave_request_id IS NOT NULL AND leave_type_name IS NOT NULL
            AND start_date IS NOT NULL AND end_date IS NOT NULL
            AND end_date >= start_date)
    ),
    CONSTRAINT leave_sheet_import_rows_line_key UNIQUE (import_id, line),
    FOREIGN KEY (tenant_id, import_id)
        REFERENCES leave_sheet_imports (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, employee_id) REFERENCES employees (tenant_id, id),
    FOREIGN KEY (tenant_id, leave_request_id) REFERENCES leave_requests (tenant_id, id)
);

CREATE INDEX leave_sheet_import_rows_by_person
    ON leave_sheet_import_rows (tenant_id, employee_id);
