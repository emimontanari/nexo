-- Legajo: optional birth date, used by the culture module's celebrations
-- view. Idempotent ALTER; the demo birthdays are deterministic UPDATEs so
-- re-running never drifts. Three of them land within 30 days of 2026-12-02
-- so the celebrations view shows content immediately.
ALTER TABLE employees ADD COLUMN IF NOT EXISTS birth_date DATE;

UPDATE employees SET birth_date = DATE '1985-03-14' WHERE email = 'marta@nexo.dev';
UPDATE employees SET birth_date = DATE '1988-07-09' WHERE email = 'hr@nexo.dev';
UPDATE employees SET birth_date = DATE '1983-04-25' WHERE email = 'lider@nexo.dev';
UPDATE employees SET birth_date = DATE '1994-12-12' WHERE email = 'colabora@nexo.dev'; -- Ana Ríos, in 10 days
UPDATE employees SET birth_date = DATE '1987-02-18' WHERE email = 'bruno@nexo.dev';
UPDATE employees SET birth_date = DATE '1992-12-24' WHERE email = 'camila@nexo.dev'; -- in 22 days
UPDATE employees SET birth_date = DATE '1990-08-30' WHERE email = 'sofia@nexo.dev';
UPDATE employees SET birth_date = DATE '1991-06-07' WHERE email = 'ivan@nexo.dev';
UPDATE employees SET birth_date = DATE '1995-09-21' WHERE email = 'julia@nexo.dev';
UPDATE employees SET birth_date = DATE '1993-05-03' WHERE email = 'kevin@nexo.dev';
UPDATE employees SET birth_date = DATE '1980-10-11' WHERE email = 'ricardo@nexo.dev';
UPDATE employees SET birth_date = DATE '1989-01-17' WHERE email = 'lucia@nexo.dev';
UPDATE employees SET birth_date = DATE '1996-03-29' WHERE email = 'tomas@nexo.dev';
UPDATE employees SET birth_date = DATE '1995-12-30' WHERE email = 'marcos@nexo.dev'; -- in 28 days
