-- What the approval of an hours request took from the hours bank (S3 of
-- `odd/tasks/licencias-referencia.md`), so its annulment returns exactly
-- that and never more, whatever the type says by then. NULL means the
-- approval took nothing: every request that is not an approved "Bolsa de
-- horas" one, and one approved without a debit.
ALTER TABLE leave_requests
    ADD COLUMN bank_minutes_consumed INTEGER NULL
        CHECK (bank_minutes_consumed > 0);

-- Requests approved before this migration: an approval of the bank type
-- in hours always took its hours (it is refused otherwise), and nothing
-- else writes such a request approved.
UPDATE leave_requests lr
   SET bank_minutes_consumed = lr.hours * 60
  FROM leave_types lt
 WHERE lt.id = lr.leave_type_id
   AND lt.tenant_id = lr.tenant_id
   AND lt.code = 'bolsa_horas'
   AND lt.unit = 'hours'
   AND lr.status = 'approved'
   AND lr.hours IS NOT NULL;
