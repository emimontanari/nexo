-- Multi-tenant foundation: organizations (tenants) and a NOT NULL
-- `tenant_id` on every data table. Existing rows (the demo data, or any
-- row written before this migration) are backfilled into the demo
-- organization, so this runs safely on a populated database and on an
-- empty one. `sessions` carries no tenant: a session's tenant is its
-- user's.

CREATE TABLE organizations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name TEXT NOT NULL,
    slug TEXT NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- The demo organization: fixed id, referenced by the seed (src/tenant.rs).
INSERT INTO organizations (id, name, slug)
VALUES ('6e65786f-0000-4000-8000-000000000001', 'Nexo Demo', 'nexo-demo');

-- Add nullable, backfill to the demo org, then enforce NOT NULL. No
-- default on purpose: every write must name its tenant explicitly.
DO $$
DECLARE
    data_table TEXT;
BEGIN
    FOREACH data_table IN ARRAY ARRAY[
        'users',
        'departments',
        'employees',
        'leave_types',
        'leave_requests',
        'leave_entitlements',
        'attendance_events',
        'shifts',
        'shift_assignments',
        'posts',
        'post_comments',
        'post_reactions',
        'company_values',
        'recognitions',
        'redemptions'
    ] LOOP
        EXECUTE format(
            'ALTER TABLE %I ADD COLUMN tenant_id UUID REFERENCES organizations(id)',
            data_table);
        EXECUTE format(
            'UPDATE %I SET tenant_id = %L',
            data_table, '6e65786f-0000-4000-8000-000000000001');
        EXECUTE format(
            'ALTER TABLE %I ALTER COLUMN tenant_id SET NOT NULL',
            data_table);
    END LOOP;
END
$$;

-- Catalogs become per-tenant: the same name/code may exist once per
-- organization. users.email (and employees.email) stay globally unique:
-- a user belongs to exactly one organization and logs in by email alone.
ALTER TABLE departments DROP CONSTRAINT departments_name_key;
ALTER TABLE departments ADD CONSTRAINT departments_tenant_name_key UNIQUE (tenant_id, name);

ALTER TABLE leave_types DROP CONSTRAINT leave_types_code_key;
ALTER TABLE leave_types ADD CONSTRAINT leave_types_tenant_code_key UNIQUE (tenant_id, code);

ALTER TABLE shifts DROP CONSTRAINT shifts_name_key;
ALTER TABLE shifts ADD CONSTRAINT shifts_tenant_name_key UNIQUE (tenant_id, name);

ALTER TABLE company_values DROP CONSTRAINT company_values_name_key;
ALTER TABLE company_values ADD CONSTRAINT company_values_tenant_name_key UNIQUE (tenant_id, name);

-- Tenant-leading indexes for the tables listed per organization (the
-- catalog UNIQUE constraints above already index their tenant_id).
-- Child tables (comments, reactions, entitlements, attendance) are
-- reached through their parent or employee and need none.
CREATE INDEX users_tenant_idx ON users(tenant_id);
CREATE INDEX employees_tenant_name_idx ON employees(tenant_id, last_name, first_name);
CREATE INDEX leave_requests_tenant_status_idx ON leave_requests(tenant_id, status);
CREATE INDEX shift_assignments_tenant_date_idx ON shift_assignments(tenant_id, date);
CREATE INDEX posts_tenant_kind_created_idx ON posts(tenant_id, kind, created_at DESC);
CREATE INDEX recognitions_tenant_created_idx ON recognitions(tenant_id, created_at DESC);
CREATE INDEX redemptions_tenant_status_idx ON redemptions(tenant_id, status, created_at DESC);
