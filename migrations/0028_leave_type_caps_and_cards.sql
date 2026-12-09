-- Per-type caps (S4) and configurable cards (S5) of
-- `odd/tasks/licencias-referencia.md`. Additive on a populated database
-- and on an empty one: no request is touched and every company keeps its
-- own catalog.
--
-- S4: a type may have its own cap per cycle (the vacation period the
-- balances count), in its unit: days, or hours for an hours type. Its
-- level follows the scale of the request rules: 'off' ("No aplica": no
-- cap, nothing is checked), 'warn' ("Avisa": whoever asks is told) or
-- 'block' ("Impide pedir": asking or approving beyond it is refused).
-- The amount is kept while the level is 'off', so turning the cap on
-- again finds it. "Vacaciones" keeps the law's engine and "Bolsa de
-- horas" its bank: neither carries a cap.
--
-- A capped type has its own balance, so it no longer deducts from the
-- shared vacation balance: the cap replaces `deducts_balance`.
ALTER TABLE leave_types
    ADD COLUMN cap_level TEXT NOT NULL DEFAULT 'off'
        CHECK (cap_level IN ('off', 'warn', 'block')),
    ADD COLUMN cap_amount INTEGER NULL CHECK (cap_amount BETWEEN 1 AND 999),
    -- S5: whether people see the type (its card, the request drawer) and
    -- where. Hidden is not archived: RR.HH. shows it again at will, and
    -- its requests keep their name everywhere. A type without a position
    -- (written outside the admin) goes after the ordered ones, by name.
    ADD COLUMN visible BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN position INTEGER NULL,
    ADD CONSTRAINT leave_types_cap_has_amount
        CHECK (cap_level = 'off' OR cap_amount IS NOT NULL),
    ADD CONSTRAINT leave_types_cap_replaces_balance
        CHECK (cap_level = 'off' OR NOT deducts_balance),
    ADD CONSTRAINT leave_types_cap_not_engine
        CHECK (cap_level = 'off' OR code NOT IN ('vacaciones', 'bolsa_horas'));

-- The reference caps, at "Impide pedir": Día de Cumpleaños 1 day, Días
-- de estudio 9 days, Licencia por Paternidad 2 days (LCT art. 158). The
-- rest stay uncapped. Only a type that never had a cap gets one (the
-- admin keeps the amount when turning a cap off), so a value RR.HH. set
-- is never overwritten.
--
-- Día de Cumpleaños and Días de estudio deducted from the shared
-- vacation balance (0026). From here on they do not: their own cap
-- replaces it (`deducts_balance` becomes FALSE with the cap). Vacation
-- balances only change for someone who already has pending or approved
-- requests of those two types (possible only since 0026): those days now
-- count against the type's own cap. Requests of "Vacaciones" and of any
-- other deducting type count exactly as before.
CREATE FUNCTION nexo_seed_leave_type_caps(company UUID)
RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    UPDATE leave_types lt
       SET cap_level = 'block', cap_amount = v.amount, deducts_balance = FALSE
      FROM (VALUES ('cumpleanos', 1), ('estudio', 9), ('paternidad', 2)) AS v(code, amount)
     WHERE lt.tenant_id = company
       AND lt.code = v.code
       AND lt.unit = 'days'
       AND lt.cap_level = 'off'
       AND lt.cap_amount IS NULL;
END
$$;

-- The reference order of the cards: Bolsa de horas, Día de Cumpleaños,
-- Días de estudio, Licencia por Enfermedad, Licencia por maternidad,
-- Vacaciones, Licencia por Excedencia, Licencia por Paternidad; any other
-- type after them, by name. Only for a company whose types have no order
-- yet: an order RR.HH. chose is never overwritten.
CREATE FUNCTION nexo_seed_leave_type_order(company UUID)
RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM leave_types
               WHERE tenant_id = company AND position IS NOT NULL) THEN
        RETURN;
    END IF;
    UPDATE leave_types lt
       SET position = ordered.n
      FROM (
        SELECT id, row_number() OVER (
                   ORDER BY CASE code
                                WHEN 'bolsa_horas' THEN 1
                                WHEN 'cumpleanos' THEN 2
                                WHEN 'estudio' THEN 3
                                WHEN 'enfermedad' THEN 4
                                WHEN 'maternidad' THEN 5
                                WHEN 'vacaciones' THEN 6
                                WHEN 'excedencia' THEN 7
                                WHEN 'paternidad' THEN 8
                                ELSE 9
                            END,
                            lower(name), id) AS n
        FROM leave_types
        WHERE tenant_id = company
      ) ordered
     WHERE lt.id = ordered.id;
END
$$;

-- Every new company gets them with its catalog (0027's trigger function).
CREATE OR REPLACE FUNCTION nexo_seed_new_company_leave_types()
RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM nexo_seed_leave_types(NEW.id);
    PERFORM nexo_seed_leave_type_descriptions(NEW.id);
    PERFORM nexo_seed_leave_type_caps(NEW.id);
    PERFORM nexo_seed_leave_type_order(NEW.id);
    RETURN NEW;
END
$$;

-- And so does every existing one.
SELECT nexo_seed_leave_type_caps(id) FROM organizations;
SELECT nexo_seed_leave_type_order(id) FROM organizations;
