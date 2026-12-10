-- Integrity of a new request (S1, S2 and S3 of odd/tasks/vacaciones-cierre.md).
--
-- S1: a person never has two pending or approved requests that share a
-- day. The server checks it when a request is created (under the person's
-- balance lock); the exclusion constraint below is the backstop.
--
-- Requests that already overlap are resolved first, without deleting any
-- row: a pending or approved request that shares a day with an
-- earlier-created pending or approved request of the same person and
-- company is cancelled (`cancelled_at = now()`, `cancelled_by = NULL`,
-- since no user did it). Earlier means an older `created_at`, and the
-- lower `id` on a tie, so the outcome does not depend on the row order.
-- The earliest request of every overlapping set stays as it was, and no
-- two kept requests overlap (the later one of such a pair would overlap
-- an earlier one). Nothing else of the cancelled rows changes: their
-- comment (`reason`), approver and decision stay; nothing is added to any
-- text a user sees.
--
-- S2: the comment of a request has up to 250 characters, as the drawer
-- counts it. The old server only trimmed the comment, so a database may
-- already hold a longer one; a value over the limit is clamped to its
-- first 250 characters just before the CHECK is added, so it is
-- truncated, not lost, and no such row can abort the migration. The
-- clamp cannot fail: `left` counts characters (a multi-byte one is kept
-- whole or dropped whole), so every row is under the limit the CHECK
-- reads and the constraint is in force for new rows as it is added. The
-- demo data holds at most 25 characters.
--
-- S3: who loaded a request (`created_by`). For an existing request it is
-- known only when it was RR.HH.'s exception (migration 0019, always an
-- admin for someone else): it takes `exception_by`. Every other existing
-- row keeps NULL, meaning unknown, and shows no author.

CREATE EXTENSION IF NOT EXISTS btree_gist;

UPDATE leave_requests r
SET status = 'cancelled',
    cancelled_at = now(),
    cancelled_by = NULL
WHERE r.status IN ('pending', 'approved')
  AND EXISTS (
      SELECT 1 FROM leave_requests o
      WHERE o.tenant_id = r.tenant_id
        AND o.employee_id = r.employee_id
        AND o.id <> r.id
        AND o.status IN ('pending', 'approved')
        AND o.start_date <= r.end_date
        AND o.end_date >= r.start_date
        AND (o.created_at, o.id) < (r.created_at, r.id)
  );

ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_no_overlap EXCLUDE USING gist (
        tenant_id WITH =,
        employee_id WITH =,
        daterange(start_date, end_date, '[]') WITH &&
    ) WHERE (status IN ('pending', 'approved'));

-- A longer comment was accepted by the old server. Clamp it to a prefix
-- of itself first: the excess is truncated, never lost, and the row can
-- otherwise reject the CHECK below and abort the whole migration.
UPDATE leave_requests
SET reason = left(reason, 250)
WHERE reason IS NOT NULL AND char_length(reason) > 250;

ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_reason_length CHECK (char_length(reason) <= 250);

ALTER TABLE leave_requests
    ADD COLUMN created_by UUID NULL REFERENCES users(id);

UPDATE leave_requests SET created_by = exception_by WHERE exception_by IS NOT NULL;
