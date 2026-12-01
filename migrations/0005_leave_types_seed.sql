-- Time-off type catalog: vacations deduct the yearly balance, the other
-- two types do not. Idempotent: re-running the migration never duplicates.
INSERT INTO leave_types (code, name, deducts_balance) VALUES
    ('vacaciones', 'Vacaciones', TRUE),
    ('permiso', 'Permiso especial', FALSE),
    ('enfermedad', 'Enfermedad', FALSE)
ON CONFLICT (code) DO NOTHING;
