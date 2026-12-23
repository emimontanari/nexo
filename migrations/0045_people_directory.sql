-- The directory of people (T2 of `odd/tasks/personas.md`, issue #94; S1,
-- S5 and S6): a new permission of the catalogue, `usuarios.ver_directorio`
-- ("Ver el directorio de personas"), that Colaborador holds by default and
-- RR.HH. may take away from the roles screen. Administrador holds every
-- permission by definition (never stored). Additive and safe on a
-- populated database and on an empty one: no existing grant changes.
--
--   * `role_permission_defaults()` lists it among Colaborador's defaults,
--     so the trigger of 0042 (`seed_role_permissions`, which reads this
--     function) gives it to every company created from now on, and the
--     test that compares the function with the catalogue's `defaults`
--     keeps holding.
--
--   * Every existing company gets it for Colaborador, also one whose
--     RR.HH. already changed Colaborador's grants: the permission did not
--     exist when they chose. Nothing is recorded in `role_changes` (like
--     the defaults of 0042, it is not a change somebody made).

CREATE OR REPLACE FUNCTION role_permission_defaults()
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
        ('collaborator', 'usuarios.ver_directorio'),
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
SELECT o.id, 'collaborator', 'usuarios.ver_directorio'
FROM organizations o
ON CONFLICT (tenant_id, role, permission) DO NOTHING;
