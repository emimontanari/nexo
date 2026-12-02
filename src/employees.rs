//! Legajo digital: employee records — CRUD for admins (no physical deletes),
//! self-view for every collaborator, and a manager-cycle guard.

#[cfg(feature = "ssr")]
use crate::auth::Role;
use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A department ("área") of the organization.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Department {
    pub id: Uuid,
    pub name: String,
}

/// An employee record ("legajo digital").
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ssr", derive(sqlx::FromRow))]
pub struct Employee {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub position: String,
    pub department_id: Option<Uuid>,
    pub department: Option<String>,
    pub manager_id: Option<Uuid>,
    pub manager_name: Option<String>,
    pub location: Option<String>,
    pub phone: Option<String>,
    pub hire_date: NaiveDate,
    pub birth_date: Option<NaiveDate>,
    pub status: String,
}

/// Form input for creating/editing an employee (all strings; validated server-side).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmployeeInput {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub position: String,
    pub department_id: Option<String>,
    pub manager_id: Option<String>,
    pub location: Option<String>,
    pub phone: Option<String>,
    pub hire_date: String,
    pub birth_date: Option<String>,
}

/// Lists all employees (admin only).
#[server]
pub async fn list_employees() -> Result<Vec<Employee>, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::employees::ssr as db;

    require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    db::list(&pool).await
}

/// The current user's own record, if linked to one.
#[server]
pub async fn my_employee() -> Result<Option<Employee>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::employees::ssr as db;

    let user = require_user().await?;
    let pool = pool().await?;
    match user.employee_id {
        Some(employee_id) => Ok(db::get(&pool, employee_id).await?),
        None => Ok(None),
    }
}

/// Departments for the form's `<select>`.
#[server]
pub async fn list_departments() -> Result<Vec<Department>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    use crate::employees::ssr as db;

    require_user().await?;
    let pool = pool().await?;
    db::list_departments(&pool).await
}

/// Data for the employee form (departments + possible managers), admin only.
#[server]
pub async fn employee_form_data() -> Result<(Vec<Department>, Vec<Employee>), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::employees::ssr as db;

    require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    let departments = db::list_departments(&pool).await?;
    let managers = db::list(&pool).await?;
    Ok((departments, managers))
}

/// Creates (`id` empty) or updates (`id` set) an employee (admin only).
#[server]
pub async fn save_employee(
    id: Option<String>,
    input: EmployeeInput,
) -> Result<Uuid, ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::employees::ssr as db;

    let user = require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    let id = parse_id(id)?;
    db::save(&pool, user.tenant_id, id, &input).await
}

/// Soft-deactivates an employee (admin only; records are never deleted).
#[server]
pub async fn deactivate_employee(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_any_role};
    use crate::employees::ssr as db;

    require_any_role(&[Role::Admin]).await?;
    let pool = pool().await?;
    let Some(id) = parse_id(Some(id))? else {
        return Err(ServerFnError::new("Id inválido."));
    };
    db::set_status(&pool, id, "inactive").await?;
    Ok(())
}

#[cfg(feature = "ssr")]
fn parse_id(id: Option<String>) -> Result<Option<Uuid>, ServerFnError> {
    match id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => Uuid::parse_str(&s)
            .map(Some)
            .map_err(|_| ServerFnError::new("Id inválido.")),
    }
}

// ---------------------------------------------------------------------------
// Server-only database layer
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{Department, Employee, EmployeeInput};
    use crate::auth::{AuthUser, Role};
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::HashSet;
    use uuid::Uuid;

    const EMPLOYEE_SELECT: &str = "\
        SELECT e.id, e.first_name, e.last_name, e.email, e.position, \
               e.department_id, d.name AS department, \
               e.manager_id, (m.first_name || ' ' || m.last_name) AS manager_name, \
               e.location, e.phone, e.hire_date, e.birth_date, e.status \
        FROM employees e \
        LEFT JOIN departments d ON d.id = e.department_id \
        LEFT JOIN employees m ON m.id = e.manager_id";

    /// All employees ordered by name (search is applied client-side).
    pub async fn list(pool: &PgPool) -> Result<Vec<Employee>, ServerFnError> {
        let rows = sqlx::query_as::<_, Employee>(&format!(
            "{EMPLOYEE_SELECT} ORDER BY e.last_name, e.first_name"
        ))
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// One employee by id, or `None`.
    pub async fn get(pool: &PgPool, id: Uuid) -> Result<Option<Employee>, ServerFnError> {
        let row = sqlx::query_as::<_, Employee>(&format!("{EMPLOYEE_SELECT} WHERE e.id = $1"))
            .bind(id)
            .fetch_optional(pool)
            .await?;
        Ok(row)
    }

    /// The record linked to `user`, if any.
    pub async fn my_record(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<Option<Employee>, ServerFnError> {
        match user.employee_id {
            Some(employee_id) => get(pool, employee_id).await,
            None => Ok(None),
        }
    }

    /// All departments ordered by name.
    pub async fn list_departments(pool: &PgPool) -> Result<Vec<Department>, ServerFnError> {
        let rows =
            sqlx::query_as::<_, Department>("SELECT id, name FROM departments ORDER BY name")
                .fetch_all(pool)
                .await?;
        Ok(rows)
    }

    /// Validates input, guards against manager cycles and duplicate emails,
    /// then inserts (into `tenant_id`) or updates. Returns the employee id.
    pub async fn save(
        pool: &PgPool,
        tenant_id: Uuid,
        id: Option<Uuid>,
        input: &EmployeeInput,
    ) -> Result<Uuid, ServerFnError> {
        validate(input)?;
        let email = input.email.trim().to_lowercase();
        let hire_date = NaiveDate::parse_from_str(&input.hire_date, "%Y-%m-%d")
            .map_err(|_| ServerFnError::new("La fecha de ingreso debe ser AAAA-MM-DD."))?;
        // Optional birth date: empty means "sin fecha" (NULL).
        let birth_date =
            match normalize_optional(&input.birth_date) {
                None => None,
                Some(text) => Some(NaiveDate::parse_from_str(&text, "%Y-%m-%d").map_err(|_| {
                    ServerFnError::new("La fecha de nacimiento debe ser AAAA-MM-DD.")
                })?),
            };
        let department_id = parse_opt_uuid(input.department_id.as_deref())?;
        let manager_id = parse_opt_uuid(input.manager_id.as_deref())?;
        let location = normalize_optional(&input.location);
        let phone = normalize_optional(&input.phone);

        if let Some(id) = id {
            ensure_no_cycle(pool, id, manager_id).await?;
        }

        let duplicate: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM employees WHERE email = $1 AND ($2::uuid IS NULL OR id <> $2)",
        )
        .bind(&email)
        .bind(id)
        .fetch_optional(pool)
        .await?;
        if duplicate.is_some() {
            return Err(ServerFnError::new("Ya existe un legajo con ese email."));
        }

        match id {
            Some(id) => {
                sqlx::query(
                    "UPDATE employees \
                     SET first_name = $1, last_name = $2, email = $3, position = $4, \
                         department_id = $5, manager_id = $6, location = $7, phone = $8, \
                         hire_date = $9, birth_date = $10 \
                     WHERE id = $11",
                )
                .bind(input.first_name.trim())
                .bind(input.last_name.trim())
                .bind(&email)
                .bind(input.position.trim())
                .bind(department_id)
                .bind(manager_id)
                .bind(&location)
                .bind(&phone)
                .bind(hire_date)
                .bind(birth_date)
                .bind(id)
                .execute(pool)
                .await?;
                Ok(id)
            }
            None => {
                let (new_id,): (Uuid,) = sqlx::query_as(
                    "INSERT INTO employees \
                     (tenant_id, first_name, last_name, email, position, department_id, \
                      manager_id, location, phone, hire_date, birth_date) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
                     RETURNING id",
                )
                .bind(tenant_id)
                .bind(input.first_name.trim())
                .bind(input.last_name.trim())
                .bind(&email)
                .bind(input.position.trim())
                .bind(department_id)
                .bind(manager_id)
                .bind(&location)
                .bind(&phone)
                .bind(hire_date)
                .bind(birth_date)
                .fetch_one(pool)
                .await?;
                Ok(new_id)
            }
        }
    }

    /// Soft status change (`active` / `inactive`); no physical deletes.
    pub async fn set_status(pool: &PgPool, id: Uuid, status: &str) -> Result<(), ServerFnError> {
        sqlx::query("UPDATE employees SET status = $1 WHERE id = $2")
            .bind(status)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Rejects a manager chain that loops back to `employee_id` (or itself).
    pub async fn ensure_no_cycle(
        pool: &PgPool,
        employee_id: Uuid,
        new_manager_id: Option<Uuid>,
    ) -> Result<(), ServerFnError> {
        let Some(mut current) = new_manager_id else {
            return Ok(());
        };
        let mut visited = HashSet::new();
        loop {
            if current == employee_id {
                return Err(ServerFnError::new(
                    "Ese manager crearía un ciclo en la línea de reporte.",
                ));
            }
            if !visited.insert(current) {
                return Err(ServerFnError::new(
                    "Ciclo detectado en la línea de reporte.",
                ));
            }
            let next: Option<(Option<Uuid>,)> =
                sqlx::query_as("SELECT manager_id FROM employees WHERE id = $1")
                    .bind(current)
                    .fetch_optional(pool)
                    .await?;
            match next {
                Some((Some(next_id),)) => current = next_id,
                _ => return Ok(()),
            }
        }
    }

    fn validate(input: &EmployeeInput) -> Result<(), ServerFnError> {
        if input.first_name.trim().is_empty() || input.last_name.trim().is_empty() {
            return Err(ServerFnError::new("Nombre y apellido son obligatorios."));
        }
        let email = input.email.trim().to_lowercase();
        if !email.contains('@') || email.len() < 5 {
            return Err(ServerFnError::new("El email no parece válido."));
        }
        if input.position.trim().is_empty() {
            return Err(ServerFnError::new("El puesto es obligatorio."));
        }
        if NaiveDate::parse_from_str(&input.hire_date, "%Y-%m-%d").is_err() {
            return Err(ServerFnError::new(
                "La fecha de ingreso debe ser AAAA-MM-DD.",
            ));
        }
        Ok(())
    }

    fn normalize_optional(value: &Option<String>) -> Option<String> {
        value
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    fn parse_opt_uuid(value: Option<&str>) -> Result<Option<Uuid>, ServerFnError> {
        match normalize_optional(&value.map(str::to_string)) {
            None => Ok(None),
            Some(s) => Uuid::parse_str(&s)
                .map(Some)
                .map_err(|_| ServerFnError::new("Id inválido en el formulario.")),
        }
    }

    /// Role helper used by this module's server functions.
    #[allow(dead_code)]
    pub async fn _unused_role_check(role: Role) -> bool {
        matches!(role, Role::Admin)
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// Admin page: searchable employee list with create/edit/deactivate.
#[component]
pub fn LegajosPage() -> impl IntoView {
    let search = RwSignal::new(String::new());
    let creating = RwSignal::new(false);
    let editing_id = RwSignal::new(None::<Uuid>);

    view! {
        <crate::auth::WithAuth>
            <div class="max-w-6xl mx-auto">
                <h1 class="text-2xl font-bold">"Legajos"</h1>
                <p class="mt-1 mb-4 text-sm text-slate-500">
                    "Altas, ediciones y desactivaciones del personal. Nunca se borra un legajo."
                </p>

                <div class="flex flex-col sm:flex-row sm:items-center gap-3 mb-4">
                    <input
                        type="search"
                        bind:value=search
                        placeholder="Buscar por nombre, email o puesto…"
                        class="w-full sm:max-w-xs rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
                    />
                    <button
                        on:click=move |_| creating.set(true)
                        class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white text-sm font-semibold px-4 py-2 transition-colors"
                    >
                        "+ Nuevo legajo"
                    </button>
                </div>

                <Suspense fallback=move || {
                    view! { <p class="text-sm text-slate-500">"Cargando…"</p> }
                }>
                    {move || {
                    let creating_now = creating.get();
                    let editing_now = editing_id.get();
                    if creating_now || editing_now.is_some() {
                        view! {
                            <EmployeeForm creating editing_id/>
                        }
                        .into_any()
                    } else {
                        Suspend::new(async move {
                            match list_employees().await {
                                Ok(employees) => view! {
                                    <div class="overflow-x-auto rounded-xl border border-slate-200 bg-white">
                                        <table class="w-full text-sm">
                                            <thead class="bg-slate-50 text-left text-slate-500">
                                                <tr>
                                                    <th class="px-4 py-3 font-medium">"Colaborador"</th>
                                                    <th class="px-4 py-3 font-medium">"Puesto"</th>
                                                    <th class="px-4 py-3 font-medium">"Área"</th>
                                                    <th class="px-4 py-3 font-medium">"Manager"</th>
                                                    <th class="px-4 py-3 font-medium">"Ingreso"</th>
                                                    <th class="px-4 py-3 font-medium">"Estado"</th>
                                                    <th class="px-4 py-3"></th>
                                                </tr>
                                            </thead>
                                            <tbody class="divide-y divide-slate-100">
                                                <For
                                                    each=move || {
                                                        let q = search.get().to_lowercase();
                                                        employees
                                                            .iter()
                                                            .filter(|e| {
                                                                q.is_empty()
                                                                    || e.first_name.to_lowercase().contains(&q)
                                                                    || e.last_name.to_lowercase().contains(&q)
                                                                    || e.email.to_lowercase().contains(&q)
                                                                    || e.position.to_lowercase().contains(&q)
                                                            })
                                                            .cloned()
                                                            .collect::<Vec<_>>()
                                                    }
                                                    key=|e| e.id
                                                    let:employee
                                                >
                                                    <tr class="hover:bg-slate-50">
                                                        <td class="px-4 py-3">
                                                            <div class="font-medium">
                                                                {employee.first_name.clone()} " " {employee.last_name.clone()}
                                                            </div>
                                                            <div class="text-slate-500">{employee.email.clone()}</div>
                                                        </td>
                                                        <td class="px-4 py-3">{employee.position.clone()}</td>
                                                        <td class="px-4 py-3">
                                                            {employee.department.clone().unwrap_or_else(|| "—".into())}
                                                        </td>
                                                        <td class="px-4 py-3">
                                                            {employee.manager_name.clone().unwrap_or_else(|| "—".into())}
                                                        </td>
                                                        <td class="px-4 py-3">
                                                            {employee.hire_date.format("%d/%m/%Y").to_string()}
                                                        </td>
                                                        <td class="px-4 py-3">
                                                            <span class=if employee.status == "active" {
                                                                "rounded-full px-2 py-0.5 text-xs font-medium bg-green-100 text-green-700"
                                                            } else {
                                                                "rounded-full px-2 py-0.5 text-xs font-medium bg-slate-100 text-slate-500"
                                                            }>
                                                                {if employee.status == "active" { "Activo" } else { "Inactivo" }}
                                                            </span>
                                                        </td>
                                                        <td class="px-4 py-3 text-right">
                                                            <button
                                                                on:click=move |_| editing_id.set(Some(employee.id))
                                                                class="text-blue-600 hover:underline text-sm font-medium"
                                                            >
                                                                "Editar"
                                                            </button>
                                                        </td>
                                                    </tr>
                                                </For>
                                            </tbody>
                                        </table>
                                    </div>
                                }
                                .into_any(),
                                Err(e) => view! {
                                    <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                        {e.to_string()}
                                    </p>
                                }
                                .into_any(),
                            }
                        })
                        .into_any()
                    }
                }}
                </Suspense>
            </div>
        </crate::auth::WithAuth>
    }
}

/// Create/edit form for an employee.
#[component]
fn EmployeeForm(creating: RwSignal<bool>, editing_id: RwSignal<Option<Uuid>>) -> impl IntoView {
    let editing = editing_id.get();
    let save_action = ServerAction::<SaveEmployee>::new();
    let deactivate_action = ServerAction::<DeactivateEmployee>::new();
    let save_value = save_action.value();
    let deactivate_value = deactivate_action.value();

    // On success, close the form; the list branch re-fetches because the
    // branch signal flips.
    Effect::new(move |_| {
        if let Some(Ok(_)) = save_value.get() {
            save_value.set(None);
            creating.set(false);
            editing_id.set(None);
        }
        if let Some(Ok(_)) = deactivate_value.get() {
            deactivate_value.set(None);
            creating.set(false);
            editing_id.set(None);
        }
    });

    let title = if editing.is_some() {
        "Editar legajo"
    } else {
        "Nuevo legajo"
    };
    let id_value = editing.map(|id| id.to_string()).unwrap_or_default();
    let default_hire = {
        #[cfg(feature = "ssr")]
        {
            chrono::Local::now()
                .date_naive()
                .format("%Y-%m-%d")
                .to_string()
        }
        #[cfg(not(feature = "ssr"))]
        {
            String::new()
        }
    };

    view! {
        <div class="max-w-2xl rounded-xl border border-slate-200 bg-white p-5">
            <div class="flex items-center justify-between mb-4">
                <h2 class="text-lg font-semibold">{title}</h2>
                <button
                    on:click=move |_| {
                        creating.set(false);
                        editing_id.set(None);
                    }
                    class="text-sm text-slate-500 hover:text-slate-800"
                >
                    "Cancelar"
                </button>
            </div>
            <Await future=employee_form_data() let:data>
                {let (departments, managers) = match data {
                    Ok((departments, managers)) => (departments.clone(), managers.clone()),
                    Err(_) => (Vec::new(), Vec::new()),
                };
                view! {
                    <div class="space-y-4">
                        <ActionForm action=save_action>
                            <input type="hidden" name="id" value=id_value.clone()/>
                            <div class="grid grid-cols-1 sm:grid-cols-2 gap-4">
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Nombre"</span>
                                    <input name="input[first_name]" required=true class=FIELD_CLASS/>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Apellido"</span>
                                    <input name="input[last_name]" required=true class=FIELD_CLASS/>
                                </label>
                                <label class="block sm:col-span-2">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Email"</span>
                                    <input name="input[email]" type="email" required=true class=FIELD_CLASS/>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Puesto"</span>
                                    <input name="input[position]" required=true class=FIELD_CLASS/>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Área"</span>
                                    <select name="input[department_id]" class=FIELD_CLASS>
                                        <option value="">"— Sin área —"</option>
                                        {departments.iter().map(|d| view! {
                                            <option value=d.id.to_string()>{d.name.clone()}</option>
                                        }).collect_view()}
                                    </select>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Manager"</span>
                                    <select name="input[manager_id]" class=FIELD_CLASS>
                                        <option value="">"— Sin manager —"</option>
                                        {managers.iter().map(|m| view! {
                                            <option value=m.id.to_string()>
                                                {m.first_name.clone()} " " {m.last_name.clone()}
                                            </option>
                                        }).collect_view()}
                                    </select>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Sede"</span>
                                    <input name="input[location]" class=FIELD_CLASS/>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Teléfono"</span>
                                    <input name="input[phone]" class=FIELD_CLASS/>
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Fecha de ingreso"</span>
                                    <input
                                        name="input[hire_date]"
                                        type="date"
                                        required=true
                                        value=default_hire.clone()
                                        class=FIELD_CLASS
                                    />
                                </label>
                                <label class="block">
                                    <span class="block text-sm font-medium text-slate-700 mb-1">"Fecha de nacimiento"</span>
                                    <input
                                        name="input[birth_date]"
                                        type="date"
                                        class=FIELD_CLASS
                                    />
                                </label>
                            </div>
                            <div class="mt-4 flex items-center gap-3">
                                <button
                                    type="submit"
                                    class="rounded-lg bg-blue-600 hover:bg-blue-700 text-white font-semibold px-4 py-2 transition-colors"
                                >
                                    "Guardar"
                                </button>
                                {move || match save_value.get() {
                                    Some(Err(ref e)) => view! {
                                        <span class="text-sm text-red-600">{e.to_string()}</span>
                                    }
                                    .into_any(),
                                    _ => ().into_any(),
                                }}
                            </div>
                        </ActionForm>
                        {editing.map(|id| view! {
                            <ActionForm action=deactivate_action>
                                <input type="hidden" name="id" value=id.to_string()/>
                                <button
                                    type="submit"
                                    class="text-sm text-red-600 hover:underline"
                                >
                                    "Desactivar legajo"
                                </button>
                            </ActionForm>
                        })}
                    </div>
                }}
            </Await>
        </div>
    }
}

/// Self-service view of the signed-in collaborator's own record.
#[component]
pub fn MiLegajoPage() -> impl IntoView {
    view! {
        <crate::auth::WithAuth>
            <div class="max-w-2xl mx-auto">
                <h1 class="text-2xl font-bold">"Mi legajo"</h1>
                <p class="mt-1 mb-4 text-sm text-slate-500">
                    "Tus datos registrados. Para corregir algo, escribile a Recursos Humanos."
                </p>
                <Await future=my_employee() let:employee>
                    {match employee.clone() {
                        Ok(None) => view! {
                            <p class="rounded-lg bg-amber-50 text-amber-700 px-4 py-3 text-sm">
                                "Tu usuario todavía no tiene un legajo asociado."
                            </p>
                        }
                        .into_any(),
                        Err(err) => view! {
                            <p class="rounded-lg bg-red-50 text-red-700 px-4 py-3 text-sm">
                                {err.to_string()}
                            </p>
                        }
                        .into_any(),
                        Ok(Some(e)) => view! {
                            <div class="rounded-xl border border-slate-200 bg-white divide-y divide-slate-100">
                                <div class="px-5 py-4 flex items-center justify-between">
                                    <div>
                                        <div class="text-lg font-semibold">
                                            {e.first_name.clone()} " " {e.last_name.clone()}
                                        </div>
                                        <div class="text-sm text-slate-500">{e.position.clone()}</div>
                                    </div>
                                    <span class="rounded-full bg-green-100 text-green-700 px-3 py-1 text-xs font-medium">
                                        {if e.status == "active" { "Activo" } else { "Inactivo" }}
                                    </span>
                                </div>
                                <dl class="px-5 py-2 text-sm grid grid-cols-[auto_1fr] gap-x-6 gap-y-2">
                                    <dt class="text-slate-500">"Email"</dt>
                                    <dd>{e.email.clone()}</dd>
                                    <dt class="text-slate-500">"Área"</dt>
                                    <dd>{e.department.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt class="text-slate-500">"Manager"</dt>
                                    <dd>{e.manager_name.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt class="text-slate-500">"Sede"</dt>
                                    <dd>{e.location.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt class="text-slate-500">"Teléfono"</dt>
                                    <dd>{e.phone.clone().unwrap_or_else(|| "—".into())}</dd>
                                    <dt class="text-slate-500">"Fecha de ingreso"</dt>
                                    <dd>{e.hire_date.format("%d/%m/%Y").to_string()}</dd>
                                </dl>
                            </div>
                        }
                        .into_any(),
                    }}
                </Await>
            </div>
        </crate::auth::WithAuth>
    }
}

/// Shared Tailwind class for form fields.
const FIELD_CLASS: &str =
    "w-full rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500";

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::ssr;
    use super::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;

    fn sample_input(email: &str, manager_id: Option<String>) -> EmployeeInput {
        EmployeeInput {
            first_name: "Ana".into(),
            last_name: "Ríos".into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: None,
            manager_id,
            location: Some("Quito".into()),
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn create_and_fetch_employee(pool: sqlx::PgPool) {
        let id = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("ana@nexo.dev", None),
        )
        .await
        .unwrap();
        let employee = ssr::get(&pool, id).await.unwrap().unwrap();
        assert_eq!(employee.first_name, "Ana");
        assert_eq!(employee.email, "ana@nexo.dev");
        assert_eq!(employee.status, "active");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_invalid_input(pool: sqlx::PgPool) {
        let bad = EmployeeInput {
            first_name: "  ".into(),
            ..sample_input("x@nexo.dev", None)
        };
        assert!(ssr::save(&pool, DEMO_ORG_ID, None, &bad).await.is_err());

        let bad_date = EmployeeInput {
            hire_date: "01-02-2024".into(),
            ..sample_input("y@nexo.dev", None)
        };
        assert!(ssr::save(&pool, DEMO_ORG_ID, None, &bad_date)
            .await
            .is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn rejects_duplicate_email(pool: sqlx::PgPool) {
        ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("dup@nexo.dev", None),
        )
        .await
        .unwrap();
        assert!(ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("dup@nexo.dev", None)
        )
        .await
        .is_err());
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn update_requires_no_manager_cycle(pool: sqlx::PgPool) {
        // a -> b  (a manages b)
        let a = ssr::save(&pool, DEMO_ORG_ID, None, &sample_input("a@nexo.dev", None))
            .await
            .unwrap();
        let b = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("b@nexo.dev", Some(a.to_string())),
        )
        .await
        .unwrap();

        // Setting a's manager to b closes a cycle: must be rejected.
        let result = ssr::save(
            &pool,
            DEMO_ORG_ID,
            Some(a),
            &sample_input("a@nexo.dev", Some(b.to_string())),
        )
        .await;
        assert!(result.is_err());

        // A valid manager chain still works.
        ssr::save(
            &pool,
            DEMO_ORG_ID,
            Some(b),
            &sample_input("b@nexo.dev", Some(a.to_string())),
        )
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn deactivate_is_soft(pool: sqlx::PgPool) {
        let id = ssr::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &sample_input("soft@nexo.dev", None),
        )
        .await
        .unwrap();
        ssr::set_status(&pool, id, "inactive").await.unwrap();
        let employee = ssr::get(&pool, id).await.unwrap().unwrap();
        assert_eq!(employee.status, "inactive");
    }
}
