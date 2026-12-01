-- Time off: types, requests and per-year entitlement overrides.
CREATE TABLE leave_types (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code TEXT NOT NULL UNIQUE, -- 'vacaciones' | 'permiso' | 'enfermedad'
    name TEXT NOT NULL,
    deducts_balance BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE leave_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    employee_id UUID NOT NULL REFERENCES employees(id),
    leave_type_id UUID NOT NULL REFERENCES leave_types(id),
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    reason TEXT,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'rejected')),
    approver_id UUID REFERENCES users(id),
    decided_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (end_date >= start_date)
);
CREATE INDEX leave_requests_employee_idx ON leave_requests(employee_id, start_date);

-- Optional per-employee/year overrides; code falls back to 15 days by default.
CREATE TABLE leave_entitlements (
    employee_id UUID NOT NULL REFERENCES employees(id),
    year INT NOT NULL,
    days INT NOT NULL DEFAULT 15 CHECK (days >= 0),
    PRIMARY KEY (employee_id, year)
);
