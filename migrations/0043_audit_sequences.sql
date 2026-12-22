-- The order of two audit records: the changes of the roles (0042) and the
-- corrections of punches (0037). Same defect, and same remedy, as the
-- policy history in 0021.
--
-- Each was read in the order of its timestamp, and a timestamp does not
-- give the order the rows were recorded in: `role_changes.changed_at` is
-- `now()`, the start of the writing transaction, and
-- `attendance_corrections.created_at` is the instant the request arrived,
-- taken before it waits for the person's lock. A clock that steps back
-- (the test VM's database clock goes back ~0.1-0.25 s about every 10 s),
-- or two writes that cross while one waits for the other's lock, stamp a
-- later row earlier, and the reader then shows it in the wrong place: a
-- role's "last change" that is not the last one, a day's record out of
-- order. `seq` is the order they were recorded in: an identity that only
-- grows, given by the database at the insert. (`id` is each table's
-- random UUID key: it says nothing about order.)
--
-- Existing rows get their `seq` deterministically, in the order each
-- reader showed them, so nothing shown changes:
--   * `role_changes` was read newest first, `changed_at DESC, id`, taking
--     the first row of each role as its last change: within one instant
--     the lowest id was shown as the last, so it gets the highest `seq`.
--   * `attendance_corrections` was read oldest first, `created_at, the
--     punch's time, id`: numbered in exactly that order.
-- Rows written after this migration take the next values of the
-- identities, above all of them.
--
-- `attendance_corrections` is append-only: its trigger
-- `attendance_corrections_immutable` refuses every UPDATE and DELETE. An
-- identity added with the column would fill the existing rows without an
-- UPDATE, but in the table's physical order, not the record's; the
-- numbering needs one UPDATE that sets `seq` and nothing else. So that
-- trigger alone is disabled around that statement and enabled right
-- after it. This is safe: the migration is one transaction, and
-- ALTER TABLE holds the table's ACCESS EXCLUSIVE lock until it ends, so
-- no other session can read or write the record while the trigger is
-- off; if anything fails, the transaction rolls back, the trigger's state
-- with it. No other column of any row changes.

-- role_changes
ALTER TABLE role_changes ADD COLUMN seq BIGINT;

UPDATE role_changes c
   SET seq = o.n
  FROM (SELECT id, row_number() OVER (ORDER BY changed_at, id DESC) AS n
          FROM role_changes) o
 WHERE c.id = o.id;

ALTER TABLE role_changes
    ALTER COLUMN seq SET NOT NULL,
    ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY;

SELECT setval(pg_get_serial_sequence('role_changes', 'seq'),
              COALESCE(max(seq), 0) + 1, false)
  FROM role_changes;

CREATE UNIQUE INDEX role_changes_seq ON role_changes (seq);

-- attendance_corrections
ALTER TABLE attendance_corrections ADD COLUMN seq BIGINT;

ALTER TABLE attendance_corrections DISABLE TRIGGER attendance_corrections_immutable;

UPDATE attendance_corrections c
   SET seq = o.n
  FROM (SELECT id, row_number() OVER (
                   ORDER BY created_at, COALESCE(new_at, previous_at), id) AS n
          FROM attendance_corrections) o
 WHERE c.id = o.id;

ALTER TABLE attendance_corrections ENABLE TRIGGER attendance_corrections_immutable;

ALTER TABLE attendance_corrections
    ALTER COLUMN seq SET NOT NULL,
    ALTER COLUMN seq ADD GENERATED ALWAYS AS IDENTITY;

SELECT setval(pg_get_serial_sequence('attendance_corrections', 'seq'),
              COALESCE(max(seq), 0) + 1, false)
  FROM attendance_corrections;

CREATE UNIQUE INDEX attendance_corrections_seq ON attendance_corrections (seq);
