-- The state of a person in the admin console's user list (S1 of
-- `odd/tasks/usuarios-roles-ajustes.md`, T2): "estado con fecha de cambio".
-- Additive and safe on a populated database and on an empty one: no row
-- changes its status, every existing account counts as already signed in
-- and every legajo gets a date for its current status.
--
-- The three states of the list are derived, never stored twice:
--   * Desactivado  — the legajo is `inactive`;
--   * Sin ingresar — the legajo is active and has an account (a `users` row
--                    of its company linked to it) that never signed in
--                    (`first_sign_in_at` empty);
--   * Activo       — any other active legajo: its account signed in at
--                    least once, or it has no account at all.
--
-- `employees.status_changed_at` is when the status was last set (the
-- legajo's creation until then; the deactivation and the reactivation
-- write it). `users.first_sign_in_at` is written once, by the first
-- session a successful sign-in opens, and never again.
--
-- Both are plain columns of rows that already carry the company
-- (`tenant_id`): no new key points at another table.

ALTER TABLE employees ADD COLUMN status_changed_at TIMESTAMPTZ;
-- Nothing recorded a change of status before this migration: the legajo's
-- creation is the only date known for its current status.
UPDATE employees SET status_changed_at = created_at;
ALTER TABLE employees
    ALTER COLUMN status_changed_at SET NOT NULL,
    ALTER COLUMN status_changed_at SET DEFAULT now();

ALTER TABLE users ADD COLUMN first_sign_in_at TIMESTAMPTZ NULL;
-- Before this migration an account was only ever created with its password
-- (the seed, or a direct insert), so every existing account counts as
-- signed in: since its oldest session still stored, or since it was
-- created when none is.
UPDATE users u
SET first_sign_in_at = COALESCE(
    (SELECT min(s.created_at) FROM sessions s WHERE s.user_id = u.id),
    u.created_at);

-- The list is sorted by creation, newest first, and paginated per company.
CREATE INDEX employees_tenant_created_idx ON employees (tenant_id, created_at DESC, id DESC);
