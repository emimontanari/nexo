//! Where a server error of the editor drawer belongs: next to the name,
//! next to the icon picker, or above the submit; and where the focus goes
//! after a failed save (the submit was disabled while saving, so the focus
//! had dropped to `<body>`).

use super::types::{DESCRIPTION_TOO_LONG, ICON_INVALID, NAME_REQUIRED, NAME_TAKEN, NAME_TOO_LONG};

/// Where the focus goes after a failed save: the field the error is about
/// (the checked icon for the icon error), else the submit button.
pub fn error_focus(message: &str) -> &'static str {
    match error_field(message) {
        ErrorField::Name => "#licencia-nombre",
        ErrorField::Icon => r#"input[name="licencia-icono"]:checked"#,
        ErrorField::Description => "#licencia-descripcion",
        ErrorField::Cap => "#licencia-tope-cantidad",
        ErrorField::Form => r#"#licencia-editor button[type="submit"]"#,
    }
}

/// The part of the drawer a server error is about.
pub(super) enum ErrorField {
    Name,
    Icon,
    /// The policy description (S7 of `odd/tasks/licencias-referencia.md`).
    Description,
    /// The cap's amount (S4).
    Cap,
    /// Anything else: shown above the submit.
    Form,
}

pub(super) fn error_field(message: &str) -> ErrorField {
    if [NAME_REQUIRED, NAME_TOO_LONG, NAME_TAKEN].contains(&message) {
        ErrorField::Name
    } else if message == ICON_INVALID {
        ErrorField::Icon
    } else if message == DESCRIPTION_TOO_LONG {
        ErrorField::Description
    } else if message == crate::leaves::caps::CAP_INVALID {
        ErrorField::Cap
    } else {
        ErrorField::Form
    }
}
