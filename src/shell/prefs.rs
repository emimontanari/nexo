//! Remembered layout preferences of the collaborator shell (F0-21): the
//! sidebar rail mode and which navigation groups are collapsed.
//!
//! They live in the browser's `localStorage`, which the server cannot read.
//! So the server (and the hydration pass) always renders the expanded
//! sidebar with every group open, and the stored preference is applied by
//! an effect right after hydration: the first client render matches the
//! server HTML and only then the sidebar changes. A missing or unreadable
//! storage (private mode, blocked cookies) just keeps the defaults.

use super::nav::NavGroup;
use leptos::prelude::*;

/// `localStorage` key of the rail mode (`"1"` on, `"0"` off).
pub const RAIL_KEY: &str = "nexo.sidebar.riel";

/// `localStorage` key of the collapsed groups (their slugs, comma-separated).
pub const COLLAPSED_KEY: &str = "nexo.sidebar.grupos-cerrados";

/// Shared, reactive shell preferences. [`ShellPrefs::provide`] creates them
/// once per shell; the sidebar, the rail toggle and the mobile drawer read
/// them with [`ShellPrefs::get`].
#[derive(Clone, Copy, Debug)]
pub struct ShellPrefs {
    rail: RwSignal<bool>,
    collapsed: RwSignal<Vec<NavGroup>>,
}

impl ShellPrefs {
    /// Preferences in the given state (not stored, not provided).
    pub fn new(rail: bool, collapsed: Vec<NavGroup>) -> Self {
        Self {
            rail: RwSignal::new(rail),
            collapsed: RwSignal::new(collapsed),
        }
    }

    /// Expanded sidebar with every group open, provided as context for the
    /// shell; the stored preference is applied after hydration.
    pub fn provide() -> Self {
        let prefs = Self::new(false, Vec::new());
        provide_context(prefs);
        // Effects only run in the browser, after hydration.
        Effect::new(move |_| prefs.restore());
        prefs
    }

    /// The preferences of the enclosing shell, or the expanded defaults
    /// outside one.
    pub fn get() -> Self {
        use_context().unwrap_or_else(|| Self::new(false, Vec::new()))
    }

    /// Whether the sidebar is in rail mode (tracked).
    pub fn rail(self) -> bool {
        self.rail.get()
    }

    /// Switches the rail mode and stores it.
    pub fn toggle_rail(self) {
        let rail = !self.rail.get_untracked();
        self.rail.set(rail);
        storage::write(RAIL_KEY, encode_rail(rail));
    }

    /// Whether `group` is collapsed (tracked).
    pub fn is_collapsed(self, group: NavGroup) -> bool {
        self.collapsed.with(|collapsed| collapsed.contains(&group))
    }

    /// Collapses or expands `group` and stores the collapsed set.
    pub fn toggle_group(self, group: NavGroup) {
        self.collapsed.update(|collapsed| {
            if let Some(at) = collapsed.iter().position(|g| *g == group) {
                collapsed.remove(at);
            } else {
                collapsed.push(group);
            }
        });
        let stored = self.collapsed.with_untracked(|c| encode_groups(c));
        storage::write(COLLAPSED_KEY, &stored);
    }

    /// Applies what the browser stored, if anything.
    fn restore(self) {
        if let Some(value) = storage::read(RAIL_KEY) {
            self.rail.set(decode_rail(&value));
        }
        if let Some(value) = storage::read(COLLAPSED_KEY) {
            self.collapsed.set(decode_groups(&value));
        }
    }
}

/// Stored form of the rail mode.
pub fn encode_rail(rail: bool) -> &'static str {
    if rail {
        "1"
    } else {
        "0"
    }
}

/// Rail mode from its stored form; anything but `"1"` is off.
pub fn decode_rail(value: &str) -> bool {
    value.trim() == "1"
}

/// Stored form of the collapsed groups, in sidebar order.
pub fn encode_groups(collapsed: &[NavGroup]) -> String {
    NavGroup::ALL
        .into_iter()
        .filter(|group| collapsed.contains(group))
        .map(NavGroup::slug)
        .collect::<Vec<_>>()
        .join(",")
}

/// Collapsed groups from their stored form; unknown slugs are ignored.
pub fn decode_groups(value: &str) -> Vec<NavGroup> {
    NavGroup::ALL
        .into_iter()
        .filter(|group| value.split(',').any(|slug| slug.trim() == group.slug()))
        .collect()
}

/// `window.localStorage` through `Reflect`, so no extra `web-sys` feature
/// is needed. Every failure (no storage, a throwing getter) is `None`.
#[cfg(target_arch = "wasm32")]
mod storage {
    use leptos::prelude::window;
    use leptos::wasm_bindgen::{JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Reflect};

    fn local_storage() -> Option<JsValue> {
        let storage = Reflect::get(window().as_ref(), &JsValue::from_str("localStorage")).ok()?;
        (!storage.is_null() && !storage.is_undefined()).then_some(storage)
    }

    fn method(target: &JsValue, name: &str) -> Option<Function> {
        Reflect::get(target, &JsValue::from_str(name))
            .ok()?
            .dyn_into()
            .ok()
    }

    pub fn read(key: &str) -> Option<String> {
        let storage = local_storage()?;
        method(&storage, "getItem")?
            .call1(&storage, &JsValue::from_str(key))
            .ok()?
            .as_string()
    }

    pub fn write(key: &str, value: &str) {
        let Some(storage) = local_storage() else {
            return;
        };
        if let Some(set_item) = method(&storage, "setItem") {
            let _ = set_item.call2(&storage, &JsValue::from_str(key), &JsValue::from_str(value));
        }
    }
}

/// Off the browser (server render, native tests) nothing is stored.
#[cfg(not(target_arch = "wasm32"))]
mod storage {
    pub fn read(_key: &str) -> Option<String> {
        None
    }

    pub fn write(_key: &str, _value: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_round_trips_and_defaults_to_off() {
        for rail in [true, false] {
            assert_eq!(decode_rail(encode_rail(rail)), rail);
        }
        assert!(!decode_rail(""));
        assert!(!decode_rail("true"));
        assert!(decode_rail(" 1 "));
    }

    #[test]
    fn collapsed_groups_round_trip_in_sidebar_order() {
        let stored = encode_groups(&[NavGroup::Personas, NavGroup::Comunicacion]);
        assert_eq!(stored, "comunicacion,personas");
        assert_eq!(
            decode_groups(&stored),
            [NavGroup::Comunicacion, NavGroup::Personas]
        );
        assert_eq!(encode_groups(&[]), "");
        assert_eq!(decode_groups(""), []);
    }

    #[test]
    fn unknown_or_messy_stored_groups_are_ignored() {
        assert_eq!(
            decode_groups(" mi-trabajo ,otro,,personas,personas"),
            [NavGroup::MiTrabajo, NavGroup::Personas]
        );
    }

    #[test]
    fn toggles_flip_only_their_own_state() {
        Owner::new().with(|| {
            let prefs = ShellPrefs::new(false, vec![NavGroup::Personas]);
            assert!(prefs.is_collapsed(NavGroup::Personas));
            assert!(!prefs.is_collapsed(NavGroup::MiTrabajo));

            prefs.toggle_group(NavGroup::Personas);
            prefs.toggle_group(NavGroup::MiTrabajo);
            assert!(!prefs.is_collapsed(NavGroup::Personas));
            assert!(prefs.is_collapsed(NavGroup::MiTrabajo));
            assert!(!prefs.is_collapsed(NavGroup::Comunicacion));
            assert!(!prefs.rail());

            prefs.toggle_rail();
            assert!(prefs.rail());
            assert!(prefs.is_collapsed(NavGroup::MiTrabajo), "rail keeps groups");
        });
    }

    #[test]
    fn outside_a_shell_the_defaults_are_expanded() {
        Owner::new().with(|| {
            let prefs = ShellPrefs::get();
            assert!(!prefs.rail());
            assert!(NavGroup::ALL.iter().all(|g| !prefs.is_collapsed(*g)));
        });
    }
}
