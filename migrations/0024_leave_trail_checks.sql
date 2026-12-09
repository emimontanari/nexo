-- Defence in depth for the trail of a rejection and of an annulment (S4
-- and S5 of `odd/tasks/vacaciones-cierre.md`): the columns migration 0022
-- added are tied to the status that carries them, so a direct write cannot
-- leave a request whose status and trail disagree, nor a reason that says
-- nothing once trimmed.
--
-- Additive and safe on a populated database. The two updates repair what is
-- obviously safe (a reason with spaces around it; a reason of only spaces
-- carries nothing, so it is left for the CHECKs to tolerate). Every CHECK
-- is added NOT VALID: PostgreSQL does not re-check the rows already there,
-- so this migration can never fail on pre-existing data -- whatever a
-- database written around the app holds, e.g. an approved request with a
-- rejection reason from before this rule -- while every new row and every
-- updated one must comply. The code that writes here already complies:
-- `decide` stores a reason only when rejecting, `annul` sets the three
-- trail columns together with the `annulled` status, and both trim the
-- reason before storing it.

UPDATE leave_requests
   SET rejection_reason = btrim(rejection_reason, E' \t\r\n')
 WHERE rejection_reason IS NOT NULL
   AND btrim(rejection_reason, E' \t\r\n') <> '';

UPDATE leave_requests
   SET annulment_reason = btrim(annulment_reason, E' \t\r\n')
 WHERE annulment_reason IS NOT NULL
   AND btrim(annulment_reason, E' \t\r\n') <> '';

-- A rejection's reason only on a rejected request.
ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_rejection_reason_only_rejected CHECK (
        rejection_reason IS NULL OR status = 'rejected'
    ) NOT VALID;

-- A stored rejection reason says something once trimmed.
ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_rejection_reason_not_blank CHECK (
        rejection_reason IS NULL OR btrim(rejection_reason, E' \t\r\n') <> ''
    ) NOT VALID;

-- The `annulled` status and the annulment's trail go together, both ways:
-- an annulled request always says who annulled it, when and why, and no
-- other status carries a trail.
ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_annulment_follows_status CHECK (
        (status = 'annulled')
        = (
            annulled_by IS NOT NULL
            AND annulled_at IS NOT NULL
            AND annulment_reason IS NOT NULL
        )
    ) NOT VALID;

-- A stored annulment reason says something once trimmed.
ALTER TABLE leave_requests
    ADD CONSTRAINT leave_requests_annulment_reason_not_blank CHECK (
        annulment_reason IS NULL OR btrim(annulment_reason, E' \t\r\n') <> ''
    ) NOT VALID;
