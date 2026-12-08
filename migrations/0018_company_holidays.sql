-- Holidays per company (S8 of odd/tasks/politicas-empresa.md). Every
-- company keeps its own list, preloaded with the national holidays of
-- Argentina of 2026 and 2027 (L8, L9) and freely edited afterwards. They
-- are only shown on the absence calendars: no day count, balance or
-- request rule reads them.

CREATE TABLE company_holidays (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    day DATE NOT NULL,
    name TEXT NOT NULL CHECK (char_length(btrim(name)) BETWEEN 1 AND 80),
    kind TEXT NOT NULL CHECK (kind IN ('holiday', 'non_working')),
    UNIQUE (tenant_id, day)
);

-- The national catalog, the same as `NATIONAL_2026` / `NATIONAL_2027` in
-- src/leaves/holidays.rs (a test keeps them equal). 2027 holds only what
-- the law sets: no tourist bridges, and the 20/11 on its own date.
CREATE FUNCTION nexo_national_holidays()
RETURNS TABLE (day DATE, name TEXT, kind TEXT)
LANGUAGE sql IMMUTABLE AS $$
    VALUES
        (DATE '2026-01-01', 'Año Nuevo', 'holiday'),
        (DATE '2026-02-16', 'Carnaval', 'holiday'),
        (DATE '2026-02-17', 'Carnaval', 'holiday'),
        (DATE '2026-03-23', 'Puente turístico', 'non_working'),
        (DATE '2026-03-24', 'Día Nacional de la Memoria por la Verdad y la Justicia', 'holiday'),
        (DATE '2026-04-02', 'Día del Veterano y de los Caídos en la Guerra de Malvinas', 'holiday'),
        (DATE '2026-04-03', 'Viernes Santo', 'holiday'),
        (DATE '2026-05-01', 'Día del Trabajo', 'holiday'),
        (DATE '2026-05-25', 'Día de la Revolución de Mayo', 'holiday'),
        (DATE '2026-06-15', 'Paso a la Inmortalidad del General Güemes (trasladado del 17/6)', 'holiday'),
        (DATE '2026-06-20', 'Paso a la Inmortalidad del General Belgrano', 'holiday'),
        (DATE '2026-07-09', 'Día de la Independencia', 'holiday'),
        (DATE '2026-07-10', 'Puente turístico', 'non_working'),
        (DATE '2026-08-17', 'Paso a la Inmortalidad del General San Martín', 'holiday'),
        (DATE '2026-10-12', 'Día del Respeto a la Diversidad Cultural', 'holiday'),
        (DATE '2026-11-23', 'Día de la Soberanía Nacional (trasladado del 20/11)', 'holiday'),
        (DATE '2026-12-07', 'Puente turístico', 'non_working'),
        (DATE '2026-12-08', 'Inmaculada Concepción de María', 'holiday'),
        (DATE '2026-12-25', 'Navidad', 'holiday'),
        (DATE '2027-01-01', 'Año Nuevo', 'holiday'),
        (DATE '2027-02-08', 'Carnaval', 'holiday'),
        (DATE '2027-02-09', 'Carnaval', 'holiday'),
        (DATE '2027-03-24', 'Día Nacional de la Memoria por la Verdad y la Justicia', 'holiday'),
        (DATE '2027-03-25', 'Jueves Santo', 'non_working'),
        (DATE '2027-03-26', 'Viernes Santo', 'holiday'),
        (DATE '2027-04-02', 'Día del Veterano y de los Caídos en la Guerra de Malvinas', 'holiday'),
        (DATE '2027-05-01', 'Día del Trabajo', 'holiday'),
        (DATE '2027-05-25', 'Día de la Revolución de Mayo', 'holiday'),
        (DATE '2027-06-20', 'Paso a la Inmortalidad del General Belgrano', 'holiday'),
        (DATE '2027-06-21', 'Paso a la Inmortalidad del General Güemes (trasladado del 17/6)', 'holiday'),
        (DATE '2027-07-09', 'Día de la Independencia', 'holiday'),
        (DATE '2027-08-16', 'Paso a la Inmortalidad del General San Martín (trasladado del 17/8)', 'holiday'),
        (DATE '2027-10-11', 'Día del Respeto a la Diversidad Cultural (trasladado del 12/10)', 'holiday'),
        (DATE '2027-11-20', 'Día de la Soberanía Nacional', 'holiday'),
        (DATE '2027-12-08', 'Inmaculada Concepción de María', 'holiday'),
        (DATE '2027-12-25', 'Navidad', 'holiday')
$$;

-- Loads the catalog into `company`'s list, skipping the days it already has.
CREATE FUNCTION nexo_seed_company_holidays(company UUID)
RETURNS void
LANGUAGE sql AS $$
    INSERT INTO company_holidays (tenant_id, day, name, kind)
    SELECT company, n.day, n.name, n.kind FROM nexo_national_holidays() n
    ON CONFLICT (tenant_id, day) DO NOTHING
$$;

-- Every new company starts with the catalog, whatever path creates it.
CREATE FUNCTION nexo_seed_new_company_holidays()
RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM nexo_seed_company_holidays(NEW.id);
    RETURN NEW;
END
$$;

CREATE TRIGGER organizations_seed_holidays
    AFTER INSERT ON organizations
    FOR EACH ROW EXECUTE FUNCTION nexo_seed_new_company_holidays();

-- And so does every existing one.
SELECT nexo_seed_company_holidays(id) FROM organizations;
