//! The reason a rejection (S4 of `odd/tasks/vacaciones-cierre.md`) and an
//! annulment (S5) must carry: trimmed, not empty, up to [`REASON_MAX`]
//! characters (`char_length`, as the CHECKs of migration 0022 count).
//! Pure: the server checks it and the inline forms say the same before
//! sending.

/// Most characters of a rejection's or an annulment's reason.
pub const REASON_MAX: usize = 300;

/// A rejection without a reason.
pub const REJECTION_REQUIRED: &str = "Escribí el motivo del rechazo.";

/// An annulment without a reason.
pub const ANNULMENT_REQUIRED: &str = "Escribí el motivo de la anulación.";

/// A reason over [`REASON_MAX`] characters.
pub const REASON_TOO_LONG: &str = "El motivo puede tener hasta 300 caracteres.";

/// The trimmed reason of a rejection, or why it is refused.
pub fn rejection_reason(raw: Option<&str>) -> Result<String, &'static str> {
    checked(raw, REJECTION_REQUIRED)
}

/// The trimmed reason of an annulment, or why it is refused.
pub fn annulment_reason(raw: Option<&str>) -> Result<String, &'static str> {
    checked(raw, ANNULMENT_REQUIRED)
}

fn checked(raw: Option<&str>, required: &'static str) -> Result<String, &'static str> {
    let text = raw.unwrap_or_default().trim();
    if text.is_empty() {
        return Err(required);
    }
    if text.chars().count() > REASON_MAX {
        return Err(REASON_TOO_LONG);
    }
    Ok(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_trimmed_required_and_bounded_in_characters() {
        assert_eq!(rejection_reason(None), Err(REJECTION_REQUIRED));
        assert_eq!(rejection_reason(Some(" \n\t ")), Err(REJECTION_REQUIRED));
        assert_eq!(annulment_reason(Some("")), Err(ANNULMENT_REQUIRED));
        assert_eq!(
            rejection_reason(Some("  Falta cobertura  ")).as_deref(),
            Ok("Falta cobertura")
        );
        // Characters, not bytes: 300 "ñ" fit, 301 do not.
        let fits = "ñ".repeat(REASON_MAX);
        assert_eq!(rejection_reason(Some(&fits)), Ok(fits.clone()));
        assert_eq!(
            annulment_reason(Some(&format!(" {fits} "))),
            Ok(fits.clone())
        );
        let over = "ñ".repeat(REASON_MAX + 1);
        assert_eq!(rejection_reason(Some(&over)), Err(REASON_TOO_LONG));
        assert_eq!(annulment_reason(Some(&over)), Err(REASON_TOO_LONG));
    }
}
