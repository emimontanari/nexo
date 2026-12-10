-- The reason of a rejection and the annulment of an approved request (S4
-- and S5 of odd/tasks/vacaciones-cierre.md). Additive, safe on a
-- populated database and on an empty one.
--
-- S4: rejecting asks for a reason of up to 300 characters, stored with
-- the decision. Requests rejected before this migration had none: they
-- keep NULL, and the CHECK only bounds a stored reason.
--
-- S5: an approved request can be annulled by the person's leader or an
-- admin, with a mandatory reason. It gets its own status, `annulled`, and
-- its own trail (`annulled_by`, `annulled_at`, `annulment_reason`), so
-- who approved it and when (`approver_id`, `decided_at`) stay as they
-- were. The three trail columns are set together or not at all. The
-- exclusion constraint of 0020 covers only pending and approved requests,
-- and every balance, calendar, overlap and quota reader counts only
-- those: an annulled request frees its dates and returns its days without
-- touching any of them. No existing row is annulled or changed here.

ALTER TABLE leave_requests DROP CONSTRAINT leave_requests_status_check;
ALTER TABLE leave_requests ADD CONSTRAINT leave_requests_status_check
    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled', 'annulled'));

ALTER TABLE leave_requests
    ADD COLUMN rejection_reason TEXT NULL,
    ADD COLUMN annulled_by UUID NULL REFERENCES users(id),
    ADD COLUMN annulled_at TIMESTAMPTZ NULL,
    ADD COLUMN annulment_reason TEXT NULL;

ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_rejection_reason_length
        CHECK (rejection_reason IS NULL OR char_length(rejection_reason) BETWEEN 1 AND 300);

ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_annulment_trail CHECK (
        (annulled_by IS NULL AND annulled_at IS NULL AND annulment_reason IS NULL)
        OR (annulled_by IS NOT NULL AND annulled_at IS NOT NULL
            AND annulment_reason IS NOT NULL
            AND char_length(annulment_reason) BETWEEN 1 AND 300)
    );
