//! What the "Planillas" tab exchanges with the server, its limits and
//! every message of the file as a whole (the row messages live with the
//! checks, in `db`).

use serde::{Deserialize, Serialize};

/// The largest file accepted, in bytes (1 MB).
pub const MAX_BYTES: usize = 1024 * 1024;

/// The most data rows accepted (the header and empty lines not counted).
pub const MAX_ROWS: usize = 2000;

pub const FILE_TOO_BIG: &str = "El archivo supera el máximo de 1 MB.";
pub const TOO_MANY_ROWS: &str =
    "La planilla tiene más de 2000 filas: dividila en varias y subilas de a una.";
pub const EMPTY_SHEET: &str =
    "La planilla está vacía: tiene que tener el encabezado y al menos una fila.";
pub const READ_FAILED: &str = "No pudimos leer el archivo. Probá de nuevo.";

/// Why a confirm with rows in error imported nothing.
pub const NOTHING_IMPORTED_ERRORS: &str =
    "Hay filas con errores: no se importó nada. Corregilas, o marcá «Importar las filas \
     válidas e ignorar las que tienen error».";
/// Why a confirm without one valid row imported nothing.
pub const NOTHING_VALID: &str = "No hay filas válidas para importar.";

/// The two sheets an admin can upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetKind {
    /// "Saldos iniciales" (#52): `email;dias` sets the opening balance.
    Balances,
    /// "Vacaciones ya otorgadas" (#53): one approved absence per row.
    Absences,
}

impl SheetKind {
    /// The template's header, in the order the template writes it.
    pub fn header(self) -> &'static str {
        match self {
            SheetKind::Balances => "email;dias",
            SheetKind::Absences => "email;tipo;desde;hasta;horas;comentario",
        }
    }

    /// The template's file name.
    pub fn file_name(self) -> &'static str {
        match self {
            SheetKind::Balances => "planilla-saldos-iniciales.csv",
            SheetKind::Absences => "planilla-vacaciones-otorgadas.csv",
        }
    }

    /// The template: the header with a UTF-8 BOM, so Excel reads it as
    /// UTF-8.
    pub fn template(self) -> String {
        format!("\u{FEFF}{}\r\n", self.header())
    }

    /// The key of its card in the page (`data-planilla`).
    pub fn key(self) -> &'static str {
        match self {
            SheetKind::Balances => "saldos",
            SheetKind::Absences => "ausencias",
        }
    }

    /// Its name in the import trail (`leave_sheet_imports.kind`).
    pub fn stored(self) -> &'static str {
        match self {
            SheetKind::Balances => "balances",
            SheetKind::Absences => "absences",
        }
    }

    /// The field of its entry in the policy's change log.
    pub fn log_field(self) -> &'static str {
        match self {
            SheetKind::Balances => "sheet_balances",
            SheetKind::Absences => "sheet_absences",
        }
    }
}

/// One data row as checked: its line in the file, the person's e-mail as
/// written, what it applies and, when it cannot be applied, why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetRow {
    pub line: usize,
    pub email: String,
    pub detail: String,
    pub error: Option<String>,
    /// Applies, but with a consequence to look at (a balance below 0).
    pub warning: Option<String>,
}

/// The check of a whole sheet: the preview, or what the confirm did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetReport {
    pub rows: Vec<SheetRow>,
    pub valid: usize,
    pub invalid: usize,
    pub warnings: usize,
    /// Set by the confirm: how many rows it wrote (0: none).
    pub imported: Option<usize>,
    /// Why the confirm wrote nothing.
    pub notice: Option<String>,
}

impl SheetReport {
    /// Whether a confirm would write something: a valid row, and no row
    /// in error unless the admin chose to skip them (`valid_only`).
    pub fn importable(&self, valid_only: bool) -> bool {
        self.valid > 0 && (valid_only || self.invalid == 0)
    }
}

/// How many imports "Últimas importaciones" lists.
pub const IMPORTS_MAX: i64 = 10;

/// A confirmed sheet as "Últimas importaciones" lists it: when (in the
/// company's zone), who, which sheet, how many rows it wrote and each one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SheetImport {
    pub when: String,
    pub who: String,
    pub kind: SheetKind,
    pub count: usize,
    pub rows: Vec<ImportedRow>,
}

/// A written row of an import: its line, the person and what changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedRow {
    pub line: usize,
    pub person: String,
    pub change: String,
}

/// "1 fila", "3 filas".
pub fn rows_text(n: usize) -> String {
    if n == 1 {
        "1 fila".into()
    } else {
        format!("{n} filas")
    }
}
