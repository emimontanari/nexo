-- In-app notifications (S7 of odd/tasks/vacaciones-cierre.md): the bell of
-- the top bar. Additive, safe on a populated database and on an empty one.
--
-- A notification belongs to exactly one user of one company: the server
-- sets both, and the composite foreign key makes the database refuse a
-- recipient of another company (users.id is already unique, so the new
-- UNIQUE (tenant_id, id) holds for every existing row). Deleting the
-- account deletes its notifications.
--
-- `kind` and `link` are data, so any module can write here: `kind` names
-- the event ("leave.approved", …) and `link` is a path inside the app
-- (never another site: it must start with a single "/"). `read_at` is NULL
-- while unread. `seq` only grows: it orders notifications written within
-- the same instant in the order they were written.

ALTER TABLE users ADD CONSTRAINT users_tenant_id_id_key UNIQUE (tenant_id, id);

CREATE TABLE notifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (char_length(kind) BETWEEN 1 AND 64),
    title TEXT NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    body TEXT NOT NULL CHECK (char_length(body) <= 1000),
    link TEXT NOT NULL CHECK (
        char_length(link) BETWEEN 1 AND 500
        AND left(link, 1) = '/'
        AND left(link, 2) NOT IN ('//', '/\')
    ),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    read_at TIMESTAMPTZ NULL,
    seq BIGINT GENERATED ALWAYS AS IDENTITY,
    FOREIGN KEY (tenant_id, user_id) REFERENCES users (tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX notifications_recipient_idx
    ON notifications (tenant_id, user_id, read_at, created_at DESC);
