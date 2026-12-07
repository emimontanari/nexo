-- A pending request its owner no longer wants is `cancelled`: it stays
-- visible in "Mis vacaciones" with its own status and counts nowhere else
-- (no absence on the calendar, no pending days, no balance consumed). The
-- check widens here instead of rewriting 0003; who cancelled it and when
-- reuse `approver_id` and `decided_at`, as a decision does.
ALTER TABLE leave_requests DROP CONSTRAINT leave_requests_status_check;
ALTER TABLE leave_requests ADD CONSTRAINT leave_requests_status_check
    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled'));
