-- Área quota and blocked dates (S6-S7 of odd/tasks/politicas-empresa.md).
-- Additive only: every área starts without a cap and no company has
-- blocked dates, so existing data reads as before.

-- The most people of an área (department) who may be away on the same
-- day before a request warns; NULL: no cap.
ALTER TABLE departments ADD COLUMN max_absent INTEGER CHECK (max_absent >= 1);

-- Periods in which the company gives no vacations: a request of a type
-- that deducts balance and falls on one of them warns ('warn') or is
-- refused ('block').
CREATE TABLE leave_blocked_dates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    name TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 60),
    start_date DATE NOT NULL,
    end_date DATE NOT NULL CHECK (end_date >= start_date),
    level TEXT NOT NULL CHECK (level IN ('warn', 'block'))
);

CREATE INDEX leave_blocked_dates_by_tenant ON leave_blocked_dates (tenant_id, start_date);
