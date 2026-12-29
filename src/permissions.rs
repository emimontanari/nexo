//! Roles and permissions (S7, S9 and S13 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T7, issue #106): three system
//! roles — Administrador, Líder, Colaborador — that accumulate, a catalogue
//! of permissions ([`catalogue`]), each company's grants of the two
//! editable roles (`role_permissions`, migration 0042), the resolver
//! ([`ssr`]) and the server side of the roles screen ([`roles`]).
//!
//! T9 migrated the guards of the inventory below one module at a time
//! (L22 of the task: the console first, then the Colaborador reads and
//! actions, then Turnos, Control horario and Vacaciones). Every row is
//! **migrated**: its server function resolves the grants once per request
//! ([`ssr::require`], or the module's own function that receives the
//! user) and the screens show what the shell brought ([`Held`]). Every
//! permission is applied ([`Info::applied`]), so [`ENFORCED`] holds.
//!
//! # What changed once the guards migrated
//!
//! Líder stopped being the stored `users.role = 'leader'` and became "has
//! at least one active direct report". With the default grants every row
//! below decides as before except (S16 and S17, confirmed by the user on
//! 15/12; pinned in `leader_tests`):
//!
//! - (a) an account stored as `'leader'` without an active direct report
//!   loses every Líder permission (the rows with "Líder" under "Who"): the
//!   Aprobaciones and Control horario pages and their endpoints, the
//!   schedule's writes and reads of a team, the leave gates, the shift
//!   catalogue's reads;
//! - (b) an account stored as `'employee'` with an active direct report
//!   gains them, over those reports — including step 3 of the leave
//!   approver chain (`leaves/approver.rs:144`, which before only named a
//!   manager stored as `'leader'`);
//! - (c) a leader also sees their own published schedule (Colaborador's
//!   `turnos.ver_propios`): before, the schedule's `View::Team` replaced
//!   the person's own view (`turnos/assignment.rs:320`), so a leader saw
//!   only their reports.
//!
//! A person RR.HH. names leave approver (of a person or an área) or
//! substitute decides the requests the chain assigns them whether or not
//! they are Líder (S19, «Estar nombrado alcanza para aprobar»), and that
//! opens nothing else ([`ssr`] says how).
//!
//! An account without a legajo that is not an admin has no role (S18, the
//! user's decision of 15/12: «Que sigan viendo lo general, como hoy»): it
//! keeps exactly the reads `require_user` gave it, the general ones of
//! the catalogue ([`Info::general`]: the Muro, Noticias, the values and
//! recognitions, the celebrations, the organigrama and the page of one's
//! legajo; and, since T2 of `odd/tasks/personas.md`, the directory of
//! people, a read of the company like the organigrama), while Colaborador
//! holds them. The guards of one's own let it
//! through to their own legajo check ([`ssr::Grants::check_own`]), so it
//! gets exactly the answers it got before; the navigation offers it the
//! general reads only.
//!
//! What stays at the call site (it is not a permission): never deciding or
//! annulling one's own request, nor loading an exception for oneself; the
//! leave approver chain (rules per person and área, substitutes, and the
//! direct leader while Líder holds `vacaciones.decidir`) as the per-request
//! authority of `vacaciones.decidir` / `vacaciones.anular`; the company of
//! every id a client sends (loaded with `tenant_id = $1`, or
//! [`ssr::reaches`]); an active legajo to post, react or comment.
//!
//! # Inventory of the guards (as of T7)
//!
//! Line numbers are those of T7 (the base of the migration); the
//! characterization of each row is in `characterization_tests`.
//!
//! "Who": who passed at T7 (Admin always passed `require_any_role`).
//! "Over": everyone of the company / direct reports (`TEAM`:
//! `e.manager_id = me AND e.id <> me`) / self. `require_user` = any
//! signed-in account.
//!
//! | Site | Protects | Who today | Over | Permission |
//! |---|---|---|---|---|
//! | `employees.rs:82` | `list_employees` | Admin | company | `usuarios.ver` · **migrated** |
//! | `employees.rs:93` | `my_employee` | require_user (None without legajo) | self | `usuarios.ver_mi_legajo` · **migrated** |
//! | `employees.rs:104` | `list_departments` | require_user | company | `organigrama.ver` · **migrated** |
//! | `employees.rs:223` + `:401` | `employee_form` (`form_data`) | Admin (inner check) | company | `usuarios.editar` · **migrated** |
//! | `employees.rs:243` | `save_employee` | Admin | company | `usuarios.editar` · **migrated** |
//! | `employees.rs:265` + `:817` | `deactivate_employee` | Admin | company | `usuarios.desactivar` · **migrated** |
//! | `employees.rs:283` + `:882` | `reactivate_employee` | Admin | company | `usuarios.desactivar` · **migrated** |
//! | `employees.rs:301` + `:719` | `future_leave_to_cancel` | Admin | company | `usuarios.desactivar` · **migrated** |
//! | `employees/users.rs:444` + `:685` | `list_users` | Admin | company | `usuarios.ver` · **migrated** |
//! | `employees/users.rs:459` | `user_filters` | Admin | company | `usuarios.ver` · **migrated** |
//! | `employees/users.rs:826` + `:685` | users CSV route | Admin | company | `usuarios.exportar` · **migrated** |
//! | `employees/access.rs` (T10a) | `invite_user`, `renew_invitation`, `reset_password_link` | Admin | company | `usuarios.editar` · **migrated** |
//! | `settings.rs:233` + `:270` | `load_settings` | Admin | company | `ajustes.generales` · **migrated** |
//! | `settings.rs:249` + `:270` | `save_settings` | Admin | company | `ajustes.generales` · **migrated** |
//! | `vacaciones/admin/policies/server.rs:147` | `save_time_zone` | Admin | company | `ajustes.generales` · **migrated** |
//! | `settings/catalog.rs:270` + `:325` | `list_catalog` | Admin | company | `ajustes.areas_y_puestos` · **migrated** |
//! | `settings/catalog.rs:290` + `:325` | `save_catalog_entry` | Admin | company | `ajustes.areas_y_puestos` · **migrated** |
//! | `settings/catalog.rs:305` + `:325` | `delete_catalog_entry` | Admin | company | `ajustes.areas_y_puestos` · **migrated** |
//! | `leaves.rs:197` | `my_leave_requests` | require_user + legajo | self | `vacaciones.solicitar` · **migrated** |
//! | `leaves.rs:214` | `create_leave_request` | require_user + legajo | self | `vacaciones.solicitar` · **migrated** |
//! | `leaves.rs:267` | `cancel_leave_request` | require_user, own request | self | `vacaciones.solicitar` · **migrated** |
//! | `vacaciones/data.rs:114` | `my_leave_balances` | require_user + legajo | self | `vacaciones.solicitar` · **migrated** |
//! | `vacaciones/data.rs:137` | `leave_balances_in_period` (own) | require_user + legajo | self | `vacaciones.solicitar` · **migrated** |
//! | `vacaciones/data.rs:209` | `leave_balances_in_period` (someone else) | Admin; Líder/stored-employee refused by role | company / active reports (`managed_people`) | `vacaciones.solicitar_por_otro` · **migrated** |
//! | `vacaciones/quota.rs:48` | `area_quota` (own) | require_user + legajo | self | `vacaciones.solicitar` · **migrated** |
//! | `vacaciones/absences.rs:610` | `area_quota` (someone else, `managed`) | Admin, Líder | company / active reports | `vacaciones.solicitar_por_otro` · **migrated** |
//! | `vacaciones/absences.rs:223` | `area_absences` | require_user | own área (Admin sees every type) | `vacaciones.ver_area` · **migrated** |
//! | `vacaciones/absences.rs:245` | `area_overlaps` | require_user | own área | `vacaciones.ver_area` · **migrated** |
//! | `vacaciones/absences.rs:265` + `:379`, `:408` | `team_absence_calendar` | Admin, Líder | company (or an área) / active reports | `vacaciones.ver_equipo` · **migrated** |
//! | `vacaciones/absences.rs:417` | the calendar's "open detail" flag | not Employee, or own | reports / self | `vacaciones.ver_equipo`, `vacaciones.solicitar` · **migrated** |
//! | `vacaciones/detail.rs:114` + `:210`-`:213` | `leave_request_detail` | the requester; stored Líder who manages them; Admin; resolved deciders | self / direct report / company | `vacaciones.solicitar`, `vacaciones.ver_equipo` (+ approver chain) · **own view migrated (`requester` absent)** · **migrated** |
//! | `vacaciones/team.rs:266` + `leaves.rs:744` | `team_leave_requests` | Admin, Líder | company / direct reports (+ approver chain) | `vacaciones.ver_equipo` · **migrated** |
//! | `vacaciones/team.rs:277` | `team_requests_csv` | Admin, Líder | as above | `vacaciones.exportar_equipo` · **migrated** |
//! | `vacaciones/team.rs:319` + `:375`, `:599` | `team_leave_balances` | Admin, Líder | company / active reports | `vacaciones.ver_equipo` · **migrated** |
//! | `vacaciones/team.rs:299` | `bulk_decide_leaves` | Admin, Líder (+ `decides` per row) | approver chain | `vacaciones.decidir` · **migrated** |
//! | `leaves.rs:241` + `leaves/approver.rs:92` | `decide_leave` | Admin, Líder (+ `decides`) | approver chain, never own | `vacaciones.decidir` · **migrated** |
//! | `leaves/annul.rs:24` + `:58` | `annul_leave` | Admin, Líder (+ `can_annul`) | approver chain, never own | `vacaciones.anular` · **migrated** |
//! | `leaves/approver.rs:144` | chain step 3 (data rule) | the manager's account stored as `'leader'` | direct report | `vacaciones.decidir` (step 3 while Líder holds it; (b) above) · **migrated** |
//! | `vacaciones/team.rs:342` + `:662` | `create_leave_request_for` | Admin, Líder | company / direct reports (any status) | `vacaciones.solicitar_por_otro` · **migrated** |
//! | `leaves/exception.rs:55` | exception grant on behalf | Admin, someone else | company | `vacaciones.cargar_excepcion` · **migrated** |
//! | `leaves/create.rs:93` | a request on behalf starting in the past | Admin | company | `vacaciones.cargar_fechas_pasadas` · **migrated** |
//! | `vacaciones/admin/server.rs:17`, `:31`, `:45`, `:59`, `:73`, `:87`, `:102`, `:117` | leave types: list, create, update, archive, unarchive, delete, visible, move | Admin | company | `vacaciones.tipos` · **migrated** |
//! | `vacaciones/types_panel.rs:51` | "Administrar" of the types (UI) | Admin | company | `vacaciones.tipos` · **migrated** |
//! | `vacaciones/admin/policies/server.rs:17`, `:34`, `:48`, `:62`, `:76`, `:90`, `:104`, `:118`, `:133` | policy, balance policy, request rules, área quotas, blocked dates, holidays, national holidays | Admin | company | `vacaciones.politicas` · **migrated** |
//! | `vacaciones/admin/policies/server.rs:164`, `:178`, `:194`, `:208` | approver rules and substitutes | Admin | company | `vacaciones.aprobadores` · **migrated** |
//! | `vacaciones/admin/policies/server.rs:223`, `:242` + `leaves/hours.rs:403`, `:452` | hours bank, extra hours | Admin | company | `vacaciones.banco_de_horas` · **migrated** |
//! | `vacaciones/admin/sheets/server.rs:17`, `:35`, `:50` + `sheets/db.rs:161`, `:301` | sheet preview, import, history | Admin | company | `vacaciones.importar` · **migrated** |
//! | `attendance/clock.rs:402`, `:418`, `:433`, `:448`, `:463` | clock state, start, pause, resume, stop | require_user + legajo | self | `reloj.fichar` · **migrated** |
//! | `attendance/clock.rs:479` | `attendance_month` | require_user + legajo | self | `reloj.ver_mis_fichadas` · **migrated** |
//! | `turnos/assignment.rs:48`, `:63`, `:79`, `:95`, `:111`, `:130`, `:146`, `:163` + `:335` | assign shift / rest / clear / pattern, update entry / pattern, edit, delete | Admin, Líder (`confirm_writes`) | company / direct reports (any status), never self | `turnos.asignar` · **migrated** |
//! | `turnos/copy.rs:78`, `:94`, `:110` | paste, preview and duplicate a schedule | Admin, Líder (`confirm_writes`) | company / direct reports | `turnos.asignar` · **migrated** |
//! | `turnos/assignment.rs:181`, `:198`, `:216` + `:375` | publish all / one, discard one | Admin, Líder (`publishes`) | company / direct reports | `turnos.publicar` · **migrated** |
//! | `turnos/assignment.rs:236`, `:255` + `:319` | `schedule_week`, `schedule_month` | require_user, by `View::of` | Admin company; Líder direct reports with drafts; Employee self, published | `turnos.ver_equipo`, `turnos.ver_propios` · **migrated** (a leader reads both: (c)) |
//! | `turnos/assignment.rs:365` | `confirm_repository` (shift from scratch, shift fields) | Admin | company | `turnos.administrar_catalogo` · **migrated** |
//! | `turnos/server.rs:28`, `:101` | `admin_shift_templates`, `admin_shift_patterns` | Admin, Líder | company | `turnos.ver_catalogo` · **migrated** |
//! | `turnos/server.rs:42`, `:56`, `:71`, `:85`, `:118`, `:133`, `:149`, `:163` | create, update, delete, restore templates and patterns | Admin | company | `turnos.administrar_catalogo` · **migrated** |
//! | `turnos/grid.rs:107` | `Viewer::of` (grid controls, UI) | Admin, Líder | — | `turnos.ver_equipo`, `turnos.asignar`, `turnos.publicar`, `turnos.ver_catalogo`, `turnos.administrar_catalogo` · **migrated** |
//! | `control_horario.rs:404` + `:482` | `time_control` | Admin, Líder (`View::of`) | company / direct reports | `control_horario.ver_equipo` · **migrated** |
//! | `control_horario/timesheet.rs:66` | `person_timesheet` | Admin, Líder | company / direct reports | `control_horario.ver_equipo` · **migrated** |
//! | `control_horario/export.rs:647` | attendance CSV route | Admin, Líder | company / direct reports | `control_horario.exportar` · **migrated** |
//! | `control_horario/corrections.rs:292` | `open_day` | Admin, Líder | company / direct reports | `control_horario.corregir` · **migrated** |
//! | `control_horario/corrections.rs:305` + `:585` | `correct_day` | Admin, Líder | company / direct reports | `control_horario.corregir` · **migrated** |
//! | `control_horario/requests.rs:222`, `:237`, `:250`, `:263` | ask, cancel, list own requests, own day | require_user + legajo | self | `control_horario.pedir_correccion` · **migrated** |
//! | `control_horario/requests.rs:276`, `:289` + `:582` | `approvals`, `pending_requests` | Admin, Líder | company / direct reports, never own | `control_horario.decidir_correcciones` · **migrated** |
//! | `control_horario/requests.rs:302` + `:847` | `decide_request` | Admin, Líder | company / direct reports, never own | `control_horario.decidir_correcciones` · **migrated** |
//! | `comms.rs:54` + `:216`, `:230` | `wall_feed` | require_user | community + own área; Admin every área | `comunicacion.ver_muro` · **migrated** |
//! | `comms.rs:66` | `news_feed` | require_user | as above | `comunicacion.ver_noticias` · **migrated** |
//! | `segments/audience.rs` (T5 of `odd/tasks/segmentacion.md`) | `audience_options` (before, `community_departments`) | require_user | company; an axis not everybody sees, Administrador | `comunicacion.publicar` · **migrated** |
//! | `segments/audience.rs` (T5 of `odd/tasks/segmentacion.md`) | `audience_reach` | require_user | company; an axis not everybody sees, Administrador | `comunicacion.publicar` · **migrated** |
//! | `segments/audience.rs` (T5 of `odd/tasks/segmentacion.md`) | `reached_people` | — (new) | company | `usuarios.segmentacion` · **migrated** |
//! | `comms.rs:96` | `create_post` (post), `edit_scheduled` (one's own; `scheduled_posts`, `scheduled_count` and `cancel_scheduled`, one's own too, need no permission) | require_user + active legajo | self | `comunicacion.publicar` · **migrated** |
//! | `comms.rs:335` | `create_post` (news) | Admin | company | `comunicacion.publicar_noticias` · **migrated** |
//! | `comms.rs:537` | news composer (UI) | Admin | — | `comunicacion.publicar_noticias` · **migrated** |
//! | `comms.rs:125`, `:140` + `:490` | `toggle_reaction`, `add_comment`, `edit_comment` (one's own), `vote_poll` | require_user + active legajo; Admin every área's post | self | `comunicacion.reaccionar_y_comentar` · **migrated** |
//! | `comms.rs` (T2 of `odd/tasks/muro-interaccion.md`) | `delete_post`, `delete_comment` (somebody else's; one's own needs no permission), `pin_post` (anybody's, one's own too) and its menu, `post_readers` (who viewed somebody else's; one's own needs no permission) | — (new) | company, what the holder reads | `comunicacion.moderar` · **migrated** |
//! | `culture.rs:78`, `:90` | `company_values`, `recognitions_feed` | require_user | company | `reconocimientos.ver` · **migrated** |
//! | `culture.rs:101`, `:118` | `recognizable_employees`, `create_recognition` | require_user + legajo | self | `reconocimientos.reconocer` · **migrated** |
//! | `culture.rs:139`, `:154`, `:169` | `my_points`, `request_redemption`, `my_redemptions` | require_user + legajo | self | `reconocimientos.canjear` · **migrated** |
//! | `culture.rs:184`, `:195` + `:571` | `pending_redemptions`, `decide_redemption` | Admin | company | `reconocimientos.decidir_canjes` · **migrated** |
//! | `culture.rs:810` | redemption queue (UI) | Admin | — | `reconocimientos.decidir_canjes` · **migrated** |
//! | `culture.rs:214` | `upcoming_celebrations` | require_user | company | `reconocimientos.ver_celebraciones` · **migrated** |
//! | `people.rs` (T2 of `odd/tasks/personas.md`) | `list_people` (the directory) | — (new) | company, active legajos | `usuarios.ver_directorio` · **migrated** |
//! | `segments.rs` (T3 and T4 of `odd/tasks/segmentacion.md`: every server function but `public_segments`; its page and its entry of the navigation) | the segmentation: its axes, their values and each person's | — (new) | company | `usuarios.segmentacion` · **migrated** |
//! | `segments.rs` (T4 of `odd/tasks/segmentacion.md`) | `public_segments` (a person's own axes, those the reader may see) | — (new) | company, active legajos | `usuarios.ver_directorio` · **migrated** |
//! | `orgchart.rs:32` + `:120` | `org_chart` | require_user | own área; Admin company (T4 of `odd/tasks/personas.md`: company for every holder; each person's e-mail only for a holder of the directory, R1-001 of its review) | `organigrama.ver` · **migrated** |
//! | `shell/admin.rs:47` (+ `shell/session.rs` `admin_session`) | the console gate | Admin | — | `consola.ingresar` · **migrated** |
//! | `showcase.rs:42` | `components_access` (internal component page) | Admin | — | `consola.ingresar` · **migrated** |
//! | `permissions/roles.rs` (T8: every server function and `ssr::allowed`) | the roles screen | Admin | — | `consola.ingresar` · **migrated** |
//! | `shell/nav.rs:138`-`:140` | navigation: Aprobaciones, Control horario (LEADERS), ADMIN_NAV (ADMINS), the rest (EVERYONE) | by entry | — | the permission of each entry's page · ADMIN_NAV **migrated** (`consola.ingresar`); the rest **migrated** (any of the page's permissions; Turnos: `turnos.ver_propios` or `turnos.ver_equipo`; Control horario: `control_horario.ver_equipo` or `.decidir_correcciones`) |
//! | `shell/nav.rs:304`, `shell/topbar.rs:130` | the console switcher | Admin | — | `consola.ingresar` · **migrated** |
//! | `auth.rs` `current_user`/`login`/`logout`, `auth/access.rs` `access_link`/`choose_password` (T10a, public: the link's token is the authority), `shell/session.rs:20`, `notifications.rs:126`-`:166`, `muro/data.rs:26` | session and one's own notifications | any account | self | none (session plumbing) |

pub mod catalogue;
pub mod editor;
pub mod page;
pub mod roles;
#[cfg(feature = "ssr")]
pub mod ssr;

pub use catalogue::{Held, Info, Module, Permission, Reach, Surface, SystemRole, CATALOGUE};
pub use page::RolesPage;

/// Whether the app's guards already decide with this model: every
/// permission of the catalogue is applied ([`Info::applied`], set as T9
/// migrates each one's guards). The roles screen says, per role, whether
/// what it saves applies yet.
pub const ENFORCED: bool = catalogue::all_applied();

/// What the signed-in user holds, as their shell brought it (nothing
/// outside a shell): what a page offers.
pub fn held() -> Held {
    leptos::prelude::use_context::<Held>().unwrap_or_default()
}

#[cfg(all(test, feature = "ssr"))]
mod characterization_tests;
#[cfg(all(test, feature = "ssr"))]
mod equivalence_tests;
#[cfg(all(test, feature = "ssr"))]
mod leader_tests;
#[cfg(all(test, feature = "ssr"))]
mod page_tests;
#[cfg(all(test, feature = "ssr"))]
mod screen_tests;
#[cfg(all(test, feature = "ssr"))]
pub(crate) mod tests;
