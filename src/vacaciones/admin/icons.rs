//! The fixed set of line icons a leave type can wear (S2): the slug the
//! database stores, the glyph it draws and the name a screen reader says.
//! Shared by the admin picker, the admin cards and the balance cards of
//! "Mis vacaciones" (S4).

use crate::ui::IconName;

/// Icon of a type that never chose one (the column default).
pub const DEFAULT_ICON: &str = "calendar-days";

/// Every icon a leave type may use, in picker order: `(slug, glyph,
/// accessible name)`.
pub const LEAVE_ICONS: &[(&str, IconName, &str)] = &[
    ("calendar-days", IconName::CalendarDays, "Calendario"),
    ("tree-palm", IconName::TreePalm, "Palmera"),
    ("stethoscope", IconName::Stethoscope, "Estetoscopio"),
    ("baby", IconName::Baby, "Bebé"),
    ("graduation-cap", IconName::GraduationCap, "Birrete"),
    ("cake", IconName::Cake, "Torta"),
    ("briefcase", IconName::Briefcase, "Maletín"),
    ("heart", IconName::Heart, "Corazón"),
    ("plane", IconName::Plane, "Avión"),
    ("house", IconName::House, "Casa"),
    ("clock", IconName::Clock, "Reloj"),
    ("shield", IconName::Shield, "Escudo"),
];

/// Whether `slug` belongs to the allowed set.
pub fn is_leave_icon(slug: &str) -> bool {
    LEAVE_ICONS.iter().any(|(allowed, ..)| *allowed == slug)
}

/// The glyph of `slug`; anything outside the set draws the default.
pub fn leave_icon(slug: &str) -> IconName {
    LEAVE_ICONS
        .iter()
        .find(|(allowed, ..)| *allowed == slug)
        .map(|(_, glyph, _)| *glyph)
        .unwrap_or(IconName::CalendarDays)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_has_twelve_distinct_icons_whose_slug_is_the_glyph() {
        assert_eq!(LEAVE_ICONS.len(), 12);
        let mut seen = std::collections::HashSet::new();
        for (slug, glyph, name) in LEAVE_ICONS {
            assert!(seen.insert(*slug), "duplicate {slug}");
            assert_eq!(glyph.slug(), *slug, "{slug}");
            assert!(!name.is_empty(), "{slug}");
            assert!(is_leave_icon(slug));
            assert_eq!(leave_icon(slug), *glyph);
        }
        assert!(is_leave_icon(DEFAULT_ICON));
    }

    #[test]
    fn unknown_slugs_are_rejected_and_draw_the_default() {
        for slug in ["", "bell", "Tree-Palm", "tree-palm ", "<svg>"] {
            assert!(!is_leave_icon(slug), "{slug:?}");
            assert_eq!(leave_icon(slug), IconName::CalendarDays, "{slug:?}");
        }
    }
}
