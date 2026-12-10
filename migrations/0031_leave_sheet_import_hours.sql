-- The hours of a row of "Vacaciones ya otorgadas" (S9 of
-- `odd/tasks/licencias-referencia.md`): a sheet may now load a type
-- requested in hours, and its trail keeps them next to the type and the
-- dates. Only an absence row has them, a whole number from 1 to 999 as
-- the request form asks. Additive: every existing row stays without hours.
ALTER TABLE leave_sheet_import_rows
    ADD COLUMN hours INTEGER NULL,
    ADD CONSTRAINT leave_sheet_import_rows_hours CHECK (
        hours IS NULL OR (leave_request_id IS NOT NULL AND hours BETWEEN 1 AND 999)
    );
