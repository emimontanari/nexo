-- Leave policies per company (S1-S5 of odd/tasks/politicas-empresa.md).
-- Additive only: a company without rows keeps the law's values (every
-- unused day carries over, the proportional first year, every request
-- rule warning with the law's numbers), so existing data reads as before.

-- The balance rules, versioned by vacation period: period P follows the
-- row with the greatest effective_from_period <= P (none: the law's). A
-- change is saved effective from the next period, so the period in force
-- and the earlier ones keep the rule they started with.
CREATE TABLE leave_balance_policies (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    effective_from_period INT NOT NULL,
    carry_over TEXT NOT NULL CHECK (carry_over IN ('all', 'third', 'none')),
    first_year TEXT NOT NULL CHECK (first_year IN ('proportional', 'full')),
    PRIMARY KEY (tenant_id, effective_from_period)
);

-- The request rules, one current row per company, in force at once: each
-- rule's level and its numbers (kept while the rule is off). Each end of
-- the window is a day some year has: 29/2 is, 30/2 and 31/4 are not.
CREATE TABLE leave_request_rules (
    tenant_id UUID PRIMARY KEY REFERENCES organizations(id) ON DELETE CASCADE,
    monday_level TEXT NOT NULL DEFAULT 'warn'
        CHECK (monday_level IN ('off', 'warn', 'block')),
    min_stretch_level TEXT NOT NULL DEFAULT 'warn'
        CHECK (min_stretch_level IN ('off', 'warn', 'block')),
    min_stretch_days INT NOT NULL DEFAULT 7 CHECK (min_stretch_days BETWEEN 1 AND 35),
    window_level TEXT NOT NULL DEFAULT 'warn'
        CHECK (window_level IN ('off', 'warn', 'block')),
    window_from_month INT NOT NULL DEFAULT 10 CHECK (window_from_month BETWEEN 1 AND 12),
    window_from_day INT NOT NULL DEFAULT 1 CHECK (window_from_day BETWEEN 1 AND 31),
    window_to_month INT NOT NULL DEFAULT 4 CHECK (window_to_month BETWEEN 1 AND 12),
    window_to_day INT NOT NULL DEFAULT 30 CHECK (window_to_day BETWEEN 1 AND 31),
    notice_level TEXT NOT NULL DEFAULT 'warn'
        CHECK (notice_level IN ('off', 'warn', 'block')),
    notice_days INT NOT NULL DEFAULT 30 CHECK (notice_days BETWEEN 0 AND 365),
    CONSTRAINT leave_request_rules_window_from_exists CHECK (
        window_from_day <= CASE window_from_month
            WHEN 2 THEN 29 WHEN 4 THEN 30 WHEN 6 THEN 30 WHEN 9 THEN 30 WHEN 11 THEN 30
            ELSE 31 END
    ),
    CONSTRAINT leave_request_rules_window_to_exists CHECK (
        window_to_day <= CASE window_to_month
            WHEN 2 THEN 29 WHEN 4 THEN 30 WHEN 6 THEN 30 WHEN 9 THEN 30 WHEN 11 THEN 30
            ELSE 31 END
    )
);

-- Who changed which value of the policy, and when (S5). Balance rules
-- name the period the new value takes effect in.
CREATE TABLE leave_policy_changes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    changed_by UUID REFERENCES users(id) ON DELETE SET NULL,
    changed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    field TEXT NOT NULL,
    effective_from_period INT,
    old_value TEXT NOT NULL,
    new_value TEXT NOT NULL
);

CREATE INDEX leave_policy_changes_by_tenant
    ON leave_policy_changes (tenant_id, changed_at DESC);
