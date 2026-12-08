-- S7 and S8 of odd/tasks/vacaciones-periodo-lct.md. Additive, safe on a
-- populated database and on an empty one.

-- S7: the vacation days a person still had pending from before the
-- company started using Nexo, loaded by RR.HH. on the legajo. They enter
-- as carry-over into the person's first period that counts. No backfill:
-- without a loaded value the balance starts at 0 (days of before are
-- never made up).
ALTER TABLE employees
    ADD COLUMN opening_leave_days INTEGER NOT NULL DEFAULT 0
        CHECK (opening_leave_days >= 0);

-- S8: who cancelled a request and when, in columns of their own, so a
-- cancellation never overwrites who approved it and when.
ALTER TABLE leave_requests
    ADD COLUMN cancelled_by UUID NULL REFERENCES users(id),
    ADD COLUMN cancelled_at TIMESTAMPTZ NULL;

-- Until now a cancellation (0012, and the offboarding of S6) stored the
-- canceller in `approver_id` and the moment in `decided_at`: for the
-- cancelled rows those columns hold the cancellation, so they move to the
-- new ones and the approval columns are emptied. For an approved request
-- that an offboarding cancelled, who had approved it and when were already
-- overwritten and are lost: it is left with no approver.
UPDATE leave_requests
SET cancelled_by = approver_id,
    cancelled_at = decided_at,
    approver_id = NULL,
    decided_at = NULL
WHERE status = 'cancelled';
