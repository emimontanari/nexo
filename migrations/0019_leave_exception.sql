-- RR.HH.'s exception (S9 of odd/tasks/politicas-empresa.md): a request
-- that a blocking rule or blocked date would refuse, loaded anyway by an
-- admin for someone else. It keeps why, who and when. Additive: every
-- existing request is no exception (the three columns empty).
ALTER TABLE leave_requests
    ADD COLUMN exception_reason TEXT NULL,
    ADD COLUMN exception_by UUID NULL REFERENCES users(id),
    ADD COLUMN exception_at TIMESTAMPTZ NULL,
    ADD CONSTRAINT leave_requests_exception_trail CHECK (
        (exception_reason IS NULL AND exception_by IS NULL AND exception_at IS NULL)
        OR (
            exception_reason IS NOT NULL AND exception_by IS NOT NULL
            AND exception_at IS NOT NULL
            AND char_length(btrim(exception_reason)) >= 1
            AND char_length(exception_reason) <= 300
        )
    );
