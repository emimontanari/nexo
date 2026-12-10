-- Configurable approvers and their substitutes (S8 of
-- odd/tasks/vacaciones-cierre.md). Additive and safe on a populated
-- database and on an empty one: both tables start empty, so every employee
-- keeps being decided by their direct manager (or RR.HH.) as before.
--
-- One rule per person or per área: the approver of an employee is the rule
-- for that person, else the rule for their área, else their direct
-- manager, else the company's admins. A substitute covers a range of days,
-- both ends included, in the company's zone: while it lasts the substitute
-- decides instead of the approver.
--
-- The approver, the substitute and both targets are users, legajos and
-- áreas of the same company: the composite foreign keys below make the
-- database refuse one of another company, so `employees` and `departments`
-- get the UNIQUE (tenant_id, id) they need, as `notifications` got in 0023.

ALTER TABLE employees
    ADD CONSTRAINT employees_tenant_id_id_key UNIQUE (tenant_id, id);
ALTER TABLE departments
    ADD CONSTRAINT departments_tenant_id_id_key UNIQUE (tenant_id, id);

CREATE TABLE leave_approver_rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    scope TEXT NOT NULL CHECK (scope IN ('employee', 'department')),
    employee_id UUID NULL,
    department_id UUID NULL,
    approver_user_id UUID NOT NULL,
    created_by UUID NULL REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- The target of the scope, and only that one.
    CONSTRAINT leave_approver_rules_target CHECK (
        (scope = 'employee' AND employee_id IS NOT NULL AND department_id IS NULL)
        OR (scope = 'department' AND department_id IS NOT NULL AND employee_id IS NULL)
    ),
    FOREIGN KEY (tenant_id, employee_id)
        REFERENCES employees (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, department_id)
        REFERENCES departments (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, approver_user_id)
        REFERENCES users (tenant_id, id) ON DELETE CASCADE
);

-- One rule per person and one per área: a second one is refused here, not
-- only by the code that writes.
CREATE UNIQUE INDEX leave_approver_rules_person_key
    ON leave_approver_rules (tenant_id, employee_id) WHERE scope = 'employee';
CREATE UNIQUE INDEX leave_approver_rules_area_key
    ON leave_approver_rules (tenant_id, department_id) WHERE scope = 'department';
CREATE INDEX leave_approver_rules_approver_idx
    ON leave_approver_rules (tenant_id, approver_user_id);

CREATE TABLE leave_approver_substitutes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    approver_user_id UUID NOT NULL,
    substitute_user_id UUID NOT NULL,
    from_date DATE NOT NULL,
    to_date DATE NOT NULL,
    created_by UUID NULL REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT leave_approver_substitutes_range CHECK (to_date >= from_date),
    CONSTRAINT leave_approver_substitutes_others
        CHECK (approver_user_id <> substitute_user_id),
    CONSTRAINT leave_approver_substitutes_approver_from_key
        UNIQUE (tenant_id, approver_user_id, from_date),
    FOREIGN KEY (tenant_id, approver_user_id)
        REFERENCES users (tenant_id, id) ON DELETE CASCADE,
    FOREIGN KEY (tenant_id, substitute_user_id)
        REFERENCES users (tenant_id, id) ON DELETE CASCADE
);

CREATE INDEX leave_approver_substitutes_substitute_idx
    ON leave_approver_substitutes (tenant_id, substitute_user_id);
