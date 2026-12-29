//! The permission catalogue (S7 and S9 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T7): one stable key per action a
//! guard protects today, grouped by module, with the Spanish label and
//! description the roles screen (T8) shows, where it lives (App or Consola),
//! how far it reaches for a non-admin holder and which system roles may
//! hold it at all.
//!
//! The list is derived from the inventory of `super` (one row per guard):
//! every distinct thing a guard protects is exactly one permission, and
//! nothing here belongs to a feature Nexo does not have. Session plumbing
//! (signing in and out, the shell's session, one's own notifications) is
//! not a permission: every signed-in account keeps it.
//!
//! Administrador holds every permission over the whole company by
//! definition; nothing about it is stored or editable. The two editable
//! roles hold what their company granted them (`role_permissions`,
//! migration 0042) among what [`Info::holders`] allows: Líder over their
//! direct reports, Colaborador over their own legajo (and, for the reads
//! that are the company's, the company).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// The three system roles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SystemRole {
    /// `users.role = 'admin'`, assigned by hand: every permission, the
    /// whole company.
    Admin,
    /// Whoever has at least one active direct report, derived per request.
    Leader,
    /// Every signed-in user with a legajo.
    Collaborator,
}

impl SystemRole {
    /// Every system role, in the screen's order.
    pub const ALL: [SystemRole; 3] = [
        SystemRole::Admin,
        SystemRole::Leader,
        SystemRole::Collaborator,
    ];

    /// The value `role_permissions.role` stores (Administrador is never
    /// stored there).
    pub const fn key(self) -> &'static str {
        match self {
            SystemRole::Admin => "admin",
            SystemRole::Leader => "leader",
            SystemRole::Collaborator => "collaborator",
        }
    }

    /// The role of a stored key.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.key() == key)
    }

    /// The name the screens show.
    pub const fn label(self) -> &'static str {
        match self {
            SystemRole::Admin => "Administrador",
            SystemRole::Leader => "Líder",
            SystemRole::Collaborator => "Colaborador",
        }
    }

    /// What the screens say of it (fixed, as its name).
    pub const fn description(self) -> &'static str {
        match self {
            SystemRole::Admin => "Acceso completo a la consola y a todos los módulos.",
            SystemRole::Leader => {
                "Personas con al menos un reporte directo; trabajan sobre su equipo."
            }
            SystemRole::Collaborator => "Todas las personas activas de la organización.",
        }
    }

    /// Whether its permissions can be edited (Administrador's cannot).
    pub const fn editable(self) -> bool {
        !matches!(self, SystemRole::Admin)
    }

    /// Whether every permission it may hold is applied ([`Info::applied`]):
    /// what the roles screen saves for it already decides in the app.
    pub fn applied(self) -> bool {
        Permission::all()
            .filter(|permission| permission.may_be_held_by(self))
            .all(|permission| permission.info().applied)
    }
}

/// The module a permission belongs to, in the screen's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Module {
    Usuarios,
    Ajustes,
    Vacaciones,
    Reloj,
    Turnos,
    ControlHorario,
    Comunicacion,
    Reconocimientos,
    Organigrama,
    Consola,
}

impl Module {
    /// The name the screens show.
    pub const fn label(self) -> &'static str {
        match self {
            Module::Usuarios => "Usuarios",
            Module::Ajustes => "Ajustes",
            Module::Vacaciones => "Vacaciones y licencias",
            Module::Reloj => "Asistencia: Reloj",
            Module::Turnos => "Asistencia: Turnos",
            Module::ControlHorario => "Asistencia: Control horario",
            Module::Comunicacion => "Comunicación: muro y noticias",
            Module::Reconocimientos => "Reconocimientos y celebraciones",
            Module::Organigrama => "Organigrama",
            Module::Consola => "Consola de administración",
        }
    }
}

/// Where the action lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Surface {
    /// The collaborator app (`/panel/*`).
    App,
    /// The admin console (`/admin/*`).
    Consola,
}

impl Surface {
    pub const fn label(self) -> &'static str {
        match self {
            Surface::App => "App",
            Surface::Consola => "Consola",
        }
    }
}

/// How far the permission reaches for a holder that is not Administrador
/// (Administrador always reaches the whole company).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Reach {
    /// The holder's own legajo (and, for the views of an área, their own
    /// área).
    Own,
    /// The holder's direct reports, never themselves.
    Team,
    /// The whole company.
    Company,
}

impl Reach {
    pub const fn label(self) -> &'static str {
        match self {
            Reach::Own => "Lo propio",
            Reach::Team => "Sus reportes directos",
            Reach::Company => "Toda la empresa",
        }
    }
}

/// One permission. The discriminant is the position in [`CATALOGUE`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Permission {
    UsersView,
    UsersExport,
    UsersEdit,
    UsersDeactivate,
    OwnProfile,
    Directory,
    Segmentation,
    SettingsGeneral,
    SettingsCatalog,
    LeaveRequestOwn,
    LeaveArea,
    LeaveTeam,
    LeaveTeamExport,
    LeaveDecide,
    LeaveAnnul,
    LeaveOnBehalf,
    LeaveException,
    LeavePastDates,
    LeaveTypes,
    LeavePolicies,
    LeaveApprovers,
    HoursBank,
    LeaveImport,
    Clock,
    ClockHistory,
    ScheduleOwn,
    ScheduleTeam,
    ScheduleAssign,
    SchedulePublish,
    ShiftCatalogView,
    ShiftCatalogEdit,
    TimeControlTeam,
    TimeControlExport,
    TimeControlCorrect,
    TimeControlDecide,
    TimeControlAsk,
    WallView,
    NewsView,
    WallPost,
    WallReact,
    NewsPublish,
    WallModerate,
    RecognitionsView,
    Recognize,
    Redeem,
    RedemptionsDecide,
    Celebrations,
    OrgChart,
    Console,
}

/// Everything the catalogue says of one permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub permission: Permission,
    /// Stable key, stored in `role_permissions.permission`.
    pub key: &'static str,
    pub module: Module,
    pub label: &'static str,
    pub description: &'static str,
    pub surface: Surface,
    /// The reach of a holder that is not Administrador.
    pub reach: Reach,
    /// The roles that may hold it at all (Administrador always).
    pub holders: &'static [SystemRole],
    /// The editable roles that hold it by default: exactly who may do it
    /// in Nexo before this model (the default grants of migration 0042).
    pub defaults: &'static [SystemRole],
    /// Whether every guard of it decides with this model (T9 migrates them
    /// module by module): what the roles screen saves for it applies.
    pub applied: bool,
    /// A read every signed-in account keeps, with or without a legajo,
    /// while Colaborador holds it (S18: 'Que sigan viendo lo general, como
    /// hoy'): Colaborador's grant of it applies to an account without a
    /// legajo too. Exactly what `require_user` let such an account see
    /// before: the Muro, Noticias, the values and recognitions, the
    /// celebrations, the organigrama and the page of one's legajo (which
    /// explains there is none); and the directory of people (T2 of
    /// `odd/tasks/personas.md`), a read of the company like the organigrama.
    pub general: bool,
    /// Why Colaborador always holds it: it may not be revoked, so a person
    /// always reaches a page of their own (the floor of the product). The
    /// roles screen shows it locked with this reason.
    pub locked: Option<&'static str>,
}

impl Info {
    /// Its guards decide with this model.
    const fn applied(mut self) -> Self {
        self.applied = true;
        self
    }

    /// A read of every signed-in account (S18).
    const fn general(mut self) -> Self {
        self.general = true;
        self
    }

    /// Colaborador always holds it, for `reason`.
    const fn locked(mut self, reason: &'static str) -> Self {
        self.locked = Some(reason);
        self
    }
}

const ADMIN: &[SystemRole] = &[SystemRole::Admin];
const LEADER: &[SystemRole] = &[SystemRole::Admin, SystemRole::Leader];
const COLLABORATOR: &[SystemRole] = &[SystemRole::Admin, SystemRole::Collaborator];
const ANYONE: &[SystemRole] = &SystemRole::ALL;
const NONE: &[SystemRole] = &[];
const BY_LEADER: &[SystemRole] = &[SystemRole::Leader];
const BY_COLLABORATOR: &[SystemRole] = &[SystemRole::Collaborator];

/// Shorthand for one entry.
#[allow(clippy::too_many_arguments)]
const fn info(
    permission: Permission,
    key: &'static str,
    module: Module,
    surface: Surface,
    reach: Reach,
    holders: &'static [SystemRole],
    defaults: &'static [SystemRole],
    label: &'static str,
    description: &'static str,
) -> Info {
    Info {
        permission,
        key,
        module,
        label,
        description,
        surface,
        reach,
        holders,
        defaults,
        applied: false,
        general: false,
        locked: None,
    }
}

use Module as M;
use Permission as P;
use Reach as R;
use Surface as S;

/// Why Colaborador always sees their legajo (the floor: after signing in,
/// there is always a page of one's own, which also says when there is no
/// legajo yet).
pub const LEGAJO_FLOOR: &str =
    "Cada persona siempre puede ver su legajo: es lo mínimo que la app le muestra.";

/// The catalogue, in [`Permission`] order (a table: one entry per line
/// group, kept as written).
#[rustfmt::skip]
pub const CATALOGUE: &[Info] = &[
    // Usuarios
    info(P::UsersView, "usuarios.ver", M::Usuarios, S::Consola, R::Company, ADMIN, NONE,
        "Ver usuarios y legajos",
        "La lista de personas de la empresa, con sus filtros y sus datos de trabajo.").applied(),
    info(P::UsersExport, "usuarios.exportar", M::Usuarios, S::Consola, R::Company, ADMIN, NONE,
        "Descargar el padrón",
        "Baja un CSV de las personas con los filtros aplicados.").applied(),
    info(P::UsersEdit, "usuarios.editar", M::Usuarios, S::Consola, R::Company, ADMIN, NONE,
        "Crear y editar legajos",
        "Da de alta personas y cambia sus datos, su jefe, su área y su puesto.").applied(),
    info(P::UsersDeactivate, "usuarios.desactivar", M::Usuarios, S::Consola, R::Company, ADMIN, NONE,
        "Desactivar y reactivar personas",
        "Les quita o les devuelve el acceso; al desactivar se cancelan sus solicitudes futuras.").applied(),
    info(P::OwnProfile, "usuarios.ver_mi_legajo", M::Usuarios, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver su legajo",
        "Sus propios datos personales y de trabajo.").applied().general().locked(LEGAJO_FLOOR),
    info(P::Directory, "usuarios.ver_directorio", M::Usuarios, S::App, R::Company, COLLABORATOR, BY_COLLABORATOR,
        "Ver el directorio de personas",
        "Las personas activas de la empresa y su perfil público: puesto, área, jefe, sede, email, ingreso y cumpleaños sin el año.").applied().general(),
    info(P::Segmentation, "usuarios.segmentacion", M::Usuarios, S::Consola, R::Company, ADMIN, NONE,
        "Administrar la segmentación",
        "Crea, edita, archiva y borra segmentaciones y sus valores, y define el valor de cada persona.").applied(),
    // Ajustes
    info(P::SettingsGeneral, "ajustes.generales", M::Ajustes, S::Consola, R::Company, ADMIN, NONE,
        "Editar los ajustes de la empresa",
        "Nombre, email de soporte, idioma, zona horaria y color de marca.").applied(),
    info(P::SettingsCatalog, "ajustes.areas_y_puestos", M::Ajustes, S::Consola, R::Company, ADMIN, NONE,
        "Administrar áreas, puestos y sedes",
        "Alta, cambios y baja de las áreas y de los catálogos de puestos y de sedes.").applied(),
    // Vacaciones y licencias
    info(P::LeaveRequestOwn, "vacaciones.solicitar", M::Vacaciones, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Pedir vacaciones y licencias",
        "Sus propias solicitudes, sus saldos y la cancelación de lo que todavía está pendiente.").applied(),
    info(P::LeaveArea, "vacaciones.ver_area", M::Vacaciones, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver las ausencias de su área",
        "El calendario y las superposiciones de su área, sin el detalle de los demás.").applied(),
    info(P::LeaveTeam, "vacaciones.ver_equipo", M::Vacaciones, S::App, R::Team, LEADER, BY_LEADER,
        "Ver solicitudes y saldos del equipo",
        "Las solicitudes, los saldos y el calendario de las personas a cargo.").applied(),
    info(P::LeaveTeamExport, "vacaciones.exportar_equipo", M::Vacaciones, S::App, R::Team, LEADER, BY_LEADER,
        "Descargar las solicitudes del equipo",
        "Baja un CSV con las solicitudes del equipo que muestra la lista.").applied(),
    info(P::LeaveDecide, "vacaciones.decidir", M::Vacaciones, S::App, R::Team, LEADER, BY_LEADER,
        "Aprobar y rechazar solicitudes",
        "Decide las solicitudes del equipo; las reglas de aprobadores y los reemplazos siguen mandando.").applied(),
    info(P::LeaveAnnul, "vacaciones.anular", M::Vacaciones, S::App, R::Team, LEADER, BY_LEADER,
        "Anular solicitudes aprobadas",
        "Deja sin efecto una solicitud ya aprobada, con motivo, y devuelve los días.").applied(),
    info(P::LeaveOnBehalf, "vacaciones.solicitar_por_otro", M::Vacaciones, S::App, R::Team, LEADER, BY_LEADER,
        "Pedir por otra persona",
        "Carga una solicitud a nombre de alguien del equipo, con sus saldos y su cupo.").applied(),
    info(P::LeaveException, "vacaciones.cargar_excepcion", M::Vacaciones, S::App, R::Team, LEADER, NONE,
        "Cargar una excepción a las reglas",
        "Al pedir por otra persona, pasa por encima de lo que bloquean las reglas, con motivo.").applied(),
    info(P::LeavePastDates, "vacaciones.cargar_fechas_pasadas", M::Vacaciones, S::App, R::Team, LEADER, NONE,
        "Cargar solicitudes con fecha pasada",
        "Al pedir por otra persona, la solicitud puede empezar antes de hoy.").applied(),
    info(P::LeaveTypes, "vacaciones.tipos", M::Vacaciones, S::Consola, R::Company, ADMIN, NONE,
        "Administrar tipos de licencia",
        "Crea, edita, ordena, oculta, archiva y borra los tipos.").applied(),
    info(P::LeavePolicies, "vacaciones.politicas", M::Vacaciones, S::Consola, R::Company, ADMIN, NONE,
        "Configurar las políticas",
        "Saldos, reglas de las solicitudes, cupos por área, fechas bloqueadas y feriados.").applied(),
    info(P::LeaveApprovers, "vacaciones.aprobadores", M::Vacaciones, S::Consola, R::Company, ADMIN, NONE,
        "Configurar aprobadores y reemplazos",
        "Quién aprueba a cada persona o área y quién lo reemplaza por un tiempo.").applied(),
    info(P::HoursBank, "vacaciones.banco_de_horas", M::Vacaciones, S::Consola, R::Company, ADMIN, NONE,
        "Administrar el banco de horas",
        "Lo prende o lo apaga y carga horas extra a una persona, con motivo.").applied(),
    info(P::LeaveImport, "vacaciones.importar", M::Vacaciones, S::Consola, R::Company, ADMIN, NONE,
        "Importar planillas",
        "Carga saldos y ausencias desde una planilla, con vista previa.").applied(),
    // Asistencia: Reloj
    info(P::Clock, "reloj.fichar", M::Reloj, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Fichar",
        "Marca la entrada, las pausas y la salida de su jornada.").applied(),
    info(P::ClockHistory, "reloj.ver_mis_fichadas", M::Reloj, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver sus fichadas",
        "El mes de sus propias marcas.").applied(),
    // Asistencia: Turnos
    info(P::ScheduleOwn, "turnos.ver_propios", M::Turnos, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver sus turnos",
        "Su propio cronograma, lo publicado.").applied(),
    info(P::ScheduleTeam, "turnos.ver_equipo", M::Turnos, S::App, R::Team, LEADER, BY_LEADER,
        "Ver los turnos del equipo",
        "El cronograma del equipo, con los cambios sin publicar.").applied(),
    info(P::ScheduleAssign, "turnos.asignar", M::Turnos, S::App, R::Team, LEADER, BY_LEADER,
        "Asignar y editar turnos",
        "Turnos, francos, patrones, copias y duplicados para el equipo.").applied(),
    info(P::SchedulePublish, "turnos.publicar", M::Turnos, S::App, R::Team, LEADER, BY_LEADER,
        "Publicar o descartar cambios",
        "Hace visibles para el equipo los cambios del cronograma, o los descarta.").applied(),
    info(P::ShiftCatalogView, "turnos.ver_catalogo", M::Turnos, S::App, R::Company, LEADER, BY_LEADER,
        "Ver los turnos y patrones de la empresa",
        "El repertorio para elegir al asignar.").applied(),
    info(P::ShiftCatalogEdit, "turnos.administrar_catalogo", M::Turnos, S::Consola, R::Company, ADMIN, NONE,
        "Administrar turnos y patrones",
        "Crea, edita, archiva y restaura; arma un turno nuevo desde el cronograma.").applied(),
    // Asistencia: Control horario
    info(P::TimeControlTeam, "control_horario.ver_equipo", M::ControlHorario, S::App, R::Team, LEADER, BY_LEADER,
        "Ver el control horario del equipo",
        "La tabla del equipo y la hoja de marcaje de cada persona.").applied(),
    info(P::TimeControlExport, "control_horario.exportar", M::ControlHorario, S::App, R::Team, LEADER, BY_LEADER,
        "Descargar reportes de asistencia",
        "Baja los reportes CSV del equipo con los filtros aplicados. Solo se aplica junto con «Ver el control horario del equipo».").applied(),
    info(P::TimeControlCorrect, "control_horario.corregir", M::ControlHorario, S::App, R::Team, LEADER, BY_LEADER,
        "Corregir fichadas",
        "Edita las marcas de un día del equipo, con motivo.").applied(),
    info(P::TimeControlDecide, "control_horario.decidir_correcciones", M::ControlHorario, S::App, R::Team, LEADER, BY_LEADER,
        "Decidir pedidos de corrección",
        "Aprueba o rechaza lo que pide el equipo sobre sus propias marcas.").applied(),
    info(P::TimeControlAsk, "control_horario.pedir_correccion", M::ControlHorario, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Pedir una corrección propia",
        "Pide cambios en sus propias marcas y sigue sus pedidos.").applied(),
    // Comunicación
    info(P::WallView, "comunicacion.ver_muro", M::Comunicacion, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver el muro",
        "Lo publicado para toda la empresa y para su área.").applied().general(),
    info(P::NewsView, "comunicacion.ver_noticias", M::Comunicacion, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Ver las noticias",
        "Las noticias para toda la empresa y para su área.").applied().general(),
    info(P::WallPost, "comunicacion.publicar", M::Comunicacion, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Publicar en el muro",
        "Escribe en el muro, para toda la empresa o para un área.").applied(),
    info(P::WallReact, "comunicacion.reaccionar_y_comentar", M::Comunicacion, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Reaccionar y comentar",
        "Reacciona, comenta y vota en lo que puede ver.").applied(),
    info(P::NewsPublish, "comunicacion.publicar_noticias", M::Comunicacion, S::App, R::Company, ADMIN, NONE,
        "Publicar noticias",
        "Noticias institucionales, fijadas o no.").applied(),
    info(P::WallModerate, "comunicacion.moderar", M::Comunicacion, S::App, R::Company, ANYONE, NONE,
        "Moderar el muro",
        "Fija publicaciones, elimina publicaciones y comentarios de otras personas, y ve quiénes vieron cada publicación, del muro y de las noticias, entre lo que puede ver.").applied(),
    // Reconocimientos y celebraciones
    info(P::RecognitionsView, "reconocimientos.ver", M::Reconocimientos, S::App, R::Company, COLLABORATOR, BY_COLLABORATOR,
        "Ver reconocimientos y valores",
        "Los valores de la empresa y los reconocimientos de todos.").applied().general(),
    info(P::Recognize, "reconocimientos.reconocer", M::Reconocimientos, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Reconocer a alguien",
        "Da un reconocimiento con un valor, un mensaje y puntos.").applied(),
    info(P::Redeem, "reconocimientos.canjear", M::Reconocimientos, S::App, R::Own, COLLABORATOR, BY_COLLABORATOR,
        "Canjear puntos",
        "Sus puntos, sus pedidos de canje y su estado.").applied(),
    info(P::RedemptionsDecide, "reconocimientos.decidir_canjes", M::Reconocimientos, S::App, R::Company, ADMIN, NONE,
        "Decidir canjes",
        "Aprueba o rechaza los pedidos de canje de la empresa.").applied(),
    info(P::Celebrations, "reconocimientos.ver_celebraciones", M::Reconocimientos, S::App, R::Company, COLLABORATOR, BY_COLLABORATOR,
        "Ver celebraciones",
        "Los cumpleaños y aniversarios que se vienen.").applied().general(),
    // Organigrama
    info(P::OrgChart, "organigrama.ver", M::Organigrama, S::App, R::Company, COLLABORATOR, BY_COLLABORATOR,
        "Ver el organigrama",
        "La estructura de toda la empresa, con el filtro por área.").applied().general(),
    // Consola
    info(P::Console, "consola.ingresar", M::Consola, S::Consola, R::Company, ADMIN, NONE,
        "Entrar a la consola",
        "La consola de administración y sus páginas internas.").applied(),
];

/// Whether every permission's guards decide with this model.
pub const fn all_applied() -> bool {
    let mut i = 0;
    while i < CATALOGUE.len() {
        if !CATALOGUE[i].applied {
            return false;
        }
        i += 1;
    }
    true
}

/// The permissions one signed-in user holds, as the shells bring them
/// (the resolver's answer for each): the screens offer only what the
/// server allows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held(BTreeSet<Permission>);

impl Held {
    /// The set of `permissions`.
    pub fn of(permissions: impl IntoIterator<Item = Permission>) -> Self {
        Self(permissions.into_iter().collect())
    }

    /// Whether `permission` is held.
    pub fn has(&self, permission: Permission) -> bool {
        self.0.contains(&permission)
    }
}

impl Permission {
    /// Every permission, in catalogue order.
    pub fn all() -> impl Iterator<Item = Permission> {
        CATALOGUE.iter().map(|info| info.permission)
    }

    /// What the catalogue says of it.
    pub fn info(self) -> &'static Info {
        &CATALOGUE[self as usize]
    }

    /// Its stable key.
    pub fn key(self) -> &'static str {
        self.info().key
    }

    /// The permission of a stored key; `None` for an unknown one (a
    /// removed permission, or a typo), which the resolver ignores.
    pub fn from_key(key: &str) -> Option<Permission> {
        CATALOGUE
            .iter()
            .find(|info| info.key == key)
            .map(|info| info.permission)
    }

    /// Whether `role` may hold it at all.
    pub fn may_be_held_by(self, role: SystemRole) -> bool {
        self.info().holders.contains(&role)
    }

    /// Whether the editable `role` holds it by default.
    pub fn default_for(self, role: SystemRole) -> bool {
        self.info().defaults.contains(&role)
    }
}
