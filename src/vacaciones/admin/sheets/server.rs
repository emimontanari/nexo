//! Server fns of the "Planillas" tab: admin only, always inside the
//! caller's company. The file travels as JSON (a CSV of up to 1 MB stays
//! about that size; URL encoding would triple it). The confirm checks the
//! submitted content again from scratch: the preview is never trusted.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;

use super::types::{SheetImport, SheetKind, SheetReport};

/// What a sheet would do, writing nothing.
#[server(input = Json)]
pub async fn preview_sheet(kind: SheetKind, content: String) -> Result<SheetReport, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveImport).await?;
    let result = async {
        let pool = pool().await?;
        super::db::run(&pool, &admin, kind, &content, super::db::Mode::Preview).await
    };
    crate::leaves::failures::logged("preview_sheet", admin.tenant_id, result.await)
}

/// Writes a sheet: every row, or (`valid_only`) the valid ones.
#[server(input = Json)]
pub async fn import_sheet(
    kind: SheetKind,
    content: String,
    valid_only: bool,
) -> Result<SheetReport, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveImport).await?;
    let result = async {
        let pool = pool().await?;
        let mode = super::db::Mode::Import { valid_only };
        super::db::run(&pool, &admin, kind, &content, mode).await
    };
    crate::leaves::failures::logged("import_sheet", admin.tenant_id, result.await)
}

/// "Últimas importaciones": the latest confirmed sheets of the company.
#[server]
pub async fn sheet_imports() -> Result<Vec<SheetImport>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (admin, _) = require(Permission::LeaveImport).await?;
    let result = async {
        let pool = pool().await?;
        super::db::recent_imports(&pool, &admin).await
    };
    crate::leaves::failures::logged("sheet_imports", admin.tenant_id, result.await)
}
