-- Shift template catalog: morning, afternoon and night shifts plus the
-- rest-day marker. Idempotent: re-running the migration never duplicates.
INSERT INTO shifts (name, start_time, end_time) VALUES
    ('Mañana', '09:00', '17:00'),
    ('Tarde', '14:00', '22:00'),
    ('Noche', '22:00', '06:00'),
    ('Descanso', '00:00', '00:00')
ON CONFLICT (name) DO NOTHING;
