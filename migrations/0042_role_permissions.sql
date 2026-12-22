-- Roles and permissions (S7, S9 and S13 of
-- `odd/tasks/usuarios-roles-ajustes.md`, T7; issue #106): "Tres roles de
-- sistema con permisos editables", cumulative, with Líder derived from
-- having direct reports. Additive and safe on a populated database and on
-- an empty one: no existing row changes and nothing reads these tables
-- until the guards migrate (T9).
--
--   * `role_permissions`: what each company grants to its two editable
--     system roles, 'leader' (Líder) and 'collaborator' (Colaborador), one
--     row per permission key of the catalogue (`src/permissions/
--     catalogue.rs`). Administrador holds every permission by definition:
--     it is never stored here. The resolver ignores a key it does not know
--     (a removed permission never breaks a sign-in) and one its role may
--     not hold.
--
--   * Every existing company, and every company created later (the trigger
--     below), starts with the DEFAULT grants: exactly what each role may do
--     in Nexo before this migration (the catalogue's `defaults`, which a
--     test compares with `role_permission_defaults()`).
--
--   * `role_changes`: who changed what and when — a grant or revocation of
--     an editable role, or an account made or unmade Administrador.
--
-- `users.role` stays as it is: 'admin' is still what makes an
-- Administrador; 'leader' becomes legacy once the guards migrate.

CREATE TABLE role_permissions (
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    permission TEXT NOT NULL,
    PRIMARY KEY (tenant_id, role, permission),
    CONSTRAINT role_permissions_role_check CHECK (role IN ('leader', 'collaborator')),
    CONSTRAINT role_permissions_permission_check
        CHECK (permission <> '' AND permission = btrim(permission))
);

CREATE TABLE role_changes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    changed_by UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    role TEXT NOT NULL,
    action TEXT NOT NULL,
    permission TEXT NULL,
    member_id UUID NULL,
    FOREIGN KEY (tenant_id, changed_by) REFERENCES users (tenant_id, id),
    FOREIGN KEY (tenant_id, member_id) REFERENCES users (tenant_id, id),
    CONSTRAINT role_changes_role_check CHECK (role IN ('admin', 'leader', 'collaborator')),
    CONSTRAINT role_changes_action_check CHECK (
        (action IN ('grant', 'revoke') AND role <> 'admin'
            AND permission IS NOT NULL AND member_id IS NULL)
        OR (action IN ('add', 'remove') AND role = 'admin'
            AND permission IS NULL AND member_id IS NOT NULL)
    )
);

-- The default grants: who may do what before this migration.
CREATE FUNCTION role_permission_defaults()
RETURNS TABLE (role TEXT, permission TEXT)
LANGUAGE sql IMMUTABLE AS $$
    VALUES
        ('leader', 'vacaciones.ver_equipo'),
        ('leader', 'vacaciones.exportar_equipo'),
        ('leader', 'vacaciones.decidir'),
        ('leader', 'vacaciones.anular'),
        ('leader', 'vacaciones.solicitar_por_otro'),
        ('leader', 'turnos.ver_equipo'),
        ('leader', 'turnos.asignar'),
        ('leader', 'turnos.publicar'),
        ('leader', 'turnos.ver_catalogo'),
        ('leader', 'control_horario.ver_equipo'),
        ('leader', 'control_horario.exportar'),
        ('leader', 'control_horario.corregir'),
        ('leader', 'control_horario.decidir_correcciones'),
        ('collaborator', 'usuarios.ver_mi_legajo'),
        ('collaborator', 'vacaciones.solicitar'),
        ('collaborator', 'vacaciones.ver_area'),
        ('collaborator', 'reloj.fichar'),
        ('collaborator', 'reloj.ver_mis_fichadas'),
        ('collaborator', 'turnos.ver_propios'),
        ('collaborator', 'control_horario.pedir_correccion'),
        ('collaborator', 'comunicacion.ver_muro'),
        ('collaborator', 'comunicacion.ver_noticias'),
        ('collaborator', 'comunicacion.publicar'),
        ('collaborator', 'comunicacion.reaccionar_y_comentar'),
        ('collaborator', 'reconocimientos.ver'),
        ('collaborator', 'reconocimientos.reconocer'),
        ('collaborator', 'reconocimientos.canjear'),
        ('collaborator', 'reconocimientos.ver_celebraciones'),
        ('collaborator', 'organigrama.ver')
$$;

INSERT INTO role_permissions (tenant_id, role, permission)
SELECT o.id, d.role, d.permission
FROM organizations o
CROSS JOIN role_permission_defaults() d;

-- A company created from now on starts with the same defaults.
CREATE FUNCTION seed_role_permissions() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO role_permissions (tenant_id, role, permission)
    SELECT NEW.id, d.role, d.permission
    FROM role_permission_defaults() d;
    RETURN NEW;
END;
$$;

CREATE TRIGGER organizations_seed_role_permissions
    AFTER INSERT ON organizations
    FOR EACH ROW EXECUTE FUNCTION seed_role_permissions();
