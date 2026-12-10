-- The policy description of a leave type (S7 of
-- `odd/tasks/licencias-referencia.md`): an optional plain text RR.HH.
-- edits, shown from the type's side panel in "Mis vacaciones". Blank is
-- stored as NULL. Additive on a populated database and on an empty one.
ALTER TABLE leave_types
    ADD COLUMN policy_description TEXT NULL
        CHECK (char_length(policy_description) <= 1000);

-- Our own summary of the rule or the law, only for the types that have
-- one; the other reference types get none. Only a type still exactly as
-- 0026 seeds it (its reference code, name, rule, icon and unit) gets it: a
-- type the company wrote or edited is left alone, and a text RR.HH.
-- already wrote is never overwritten.
CREATE FUNCTION nexo_seed_leave_type_descriptions(company UUID)
RETURNS void
LANGUAGE plpgsql AS $$
BEGIN
    UPDATE leave_types lt
       SET policy_description = v.text
      FROM (VALUES
        ('vacaciones', 'Vacaciones', TRUE, 'tree-palm', 'days', E'Vacaciones anuales pagas, en días corridos, según la antigüedad al 31 de diciembre de cada año:\n• Hasta 5 años: 14 días.\n• Más de 5 años: 21 días.\n• Más de 10 años: 28 días.\n• Más de 20 años: 35 días.\nLey de Contrato de Trabajo, art. 150.'),
        ('paternidad', 'Licencia por Paternidad', FALSE, 'baby', 'days', E'Licencia paga de 2 días corridos por el nacimiento de un hijo o una hija.\nLey de Contrato de Trabajo, art. 158.'),
        ('excedencia', 'Licencia por Excedencia', FALSE, 'briefcase', 'days', E'Al terminar la licencia por maternidad se puede optar por un período de excedencia sin goce de sueldo, de 3 a 6 meses. Hace falta tener al menos 1 año de antigüedad en la empresa, y ese tiempo no se computa como tiempo de servicio.\nLey de Contrato de Trabajo, arts. 183 a 186.'),
        ('bolsa_horas', 'Bolsa de horas', FALSE, 'clock', 'hours', 'Las horas extra trabajadas se suman a la bolsa de horas para tomarlas más adelante como tiempo libre. Cada solicitud aprobada descuenta de la bolsa las horas pedidas.')
      ) AS v(code, name, deducts_balance, icon, unit, text)
     WHERE lt.tenant_id = company
       AND lt.code = v.code
       AND lt.name = v.name
       AND lt.deducts_balance = v.deducts_balance
       AND lt.icon = v.icon
       AND lt.unit = v.unit
       AND lt.policy_description IS NULL;
END
$$;

-- Every new company gets them with its catalog (0026's trigger function).
CREATE OR REPLACE FUNCTION nexo_seed_new_company_leave_types()
RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    PERFORM nexo_seed_leave_types(NEW.id);
    PERFORM nexo_seed_leave_type_descriptions(NEW.id);
    RETURN NEW;
END
$$;

-- And so does every existing one.
SELECT nexo_seed_leave_type_descriptions(id) FROM organizations;
