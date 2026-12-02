-- Cultura: the company value catalog, peer recognitions and point
-- redemption requests. Idempotent: IF NOT EXISTS + ON CONFLICT DO NOTHING.

CREATE TABLE IF NOT EXISTS company_values (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    emoji TEXT NOT NULL,
    name TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS recognitions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    from_employee_id UUID NOT NULL REFERENCES employees(id),
    to_employee_id UUID NOT NULL REFERENCES employees(id),
    value_id UUID NOT NULL REFERENCES company_values(id),
    message TEXT NOT NULL CHECK (length(trim(message)) > 0 AND length(message) <= 500),
    points INT NOT NULL CHECK (points IN (10, 25, 50)),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (from_employee_id <> to_employee_id)
);
CREATE INDEX IF NOT EXISTS recognitions_created_idx ON recognitions(created_at DESC);
CREATE INDEX IF NOT EXISTS recognitions_to_idx ON recognitions(to_employee_id);

CREATE TABLE IF NOT EXISTS redemptions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    employee_id UUID NOT NULL REFERENCES employees(id),
    points INT NOT NULL CHECK (points > 0),
    description TEXT NOT NULL CHECK (length(trim(description)) > 0 AND length(description) <= 500),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending','approved','rejected')),
    decided_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS redemptions_employee_idx ON redemptions(employee_id);
CREATE INDEX IF NOT EXISTS redemptions_status_idx ON redemptions(status, created_at DESC);

-- Value catalog (seeded; re-running the migration never duplicates).
INSERT INTO company_values (emoji, name) VALUES
    ('🏆','Excelencia'),
    ('🤝','Trabajo en equipo'),
    ('💡','Innovación'),
    ('🫶','Cercanía')
ON CONFLICT (name) DO NOTHING;
