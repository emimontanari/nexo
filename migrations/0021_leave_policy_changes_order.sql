-- The order of the policy history (S1-S5 of `odd/tasks/politicas-empresa.md`,
-- S10 of `odd/tasks/vacaciones-cierre.md`).
--
-- The history is read newest first, and `changed_at` does not decide that
-- order on its own: it is `now()`, the transaction's start, so two changes
-- of one field written by two fast transactions can share its microsecond.
-- Ordering by `(changed_at, field)` then leaves those rows in whatever
-- order the database returns them (the tests saw the history flip between
-- runs). `seq` is the tiebreaker: an identity that only grows, so the
-- order is the one the changes were written in, always. (`id` is taken:
-- it is the row's UUID key since 0016.)
--
-- Existing rows get their `seq` deterministically, so the history they
-- show does not change: it was read `changed_at DESC, field` and is now
-- read `changed_at DESC, seq DESC`, so within one instant a lower field
-- gets a higher `seq`; within one instant and field, the physical order
-- (`ctid`, the closest thing to the order they were written in) decides,
-- so the later row shows first, as a new one would. Changes written after
-- this migration take the next values of the identity, above all of them.
ALTER TABLE leave_policy_changes ADD COLUMN seq BIGINT;

UPDATE leave_policy_changes c
   SET seq = o.n
  FROM (SELECT id, row_number() OVER (ORDER BY changed_at, field DESC, ctid) AS n
          FROM leave_policy_changes) o
 WHERE c.id = o.id;

ALTER TABLE leave_policy_changes
    ALTER COLUMN seq SET NOT NULL,
    ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY;

-- The identity starts after the backfilled values.
SELECT setval(pg_get_serial_sequence('leave_policy_changes', 'seq'),
              COALESCE(max(seq), 0) + 1, false)
  FROM leave_policy_changes;

CREATE UNIQUE INDEX leave_policy_changes_seq ON leave_policy_changes (seq);
