//! The state of one sheet's card and its actions: reading the chosen
//! file in the browser, the preview and the confirm. Every write after an
//! `await` is a `try_` one (the tab may be gone) and only the latest file's
//! answer is kept.

use leptos::prelude::*;

use super::server::{import_sheet, preview_sheet};
use super::types::{rows_text, SheetKind, SheetReport};
use crate::vacaciones::request::error_text;

#[derive(Clone, Copy)]
pub struct SheetState {
    /// The chosen file: its name and content.
    pub file: RwSignal<Option<(String, String)>>,
    /// The latest check: the preview, or what the confirm did.
    pub report: RwSignal<Option<SheetReport>>,
    /// "Importar las filas válidas e ignorar las que tienen error".
    pub valid_only: RwSignal<bool>,
    /// A preview or a confirm is on its way.
    pub busy: RwSignal<bool>,
    /// Why the file could not be read or checked.
    pub error: RwSignal<Option<String>>,
    /// What the last confirm wrote.
    pub done: RwSignal<Option<String>>,
    /// Bumped by every file chosen: an older answer is dropped.
    generation: RwSignal<u64>,
}

impl Default for SheetState {
    fn default() -> Self {
        Self::new()
    }
}

impl SheetState {
    pub fn new() -> Self {
        Self {
            file: RwSignal::new(None),
            report: RwSignal::new(None),
            valid_only: RwSignal::new(false),
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            done: RwSignal::new(None),
            generation: RwSignal::new(0),
        }
    }

    /// Whether the confirm can run now (tracked: the button reads it).
    pub fn can_confirm(self) -> bool {
        let valid_only = self.valid_only.get();
        !self.busy.get()
            && self.file.with(Option::is_some)
            && self.report.with(|report| {
                report
                    .as_ref()
                    .is_some_and(|report| report.importable(valid_only))
            })
    }

    fn can_confirm_untracked(self) -> bool {
        leptos::prelude::untrack(|| self.can_confirm())
    }

    /// A new file was chosen: forgets the last one and its answers. Returns
    /// the generation the file's answers must carry.
    pub fn restart(self) -> u64 {
        self.generation.update(|n| *n += 1);
        self.file.set(None);
        self.report.set(None);
        self.error.set(None);
        self.done.set(None);
        self.busy.set(false);
        self.generation.get_untracked()
    }

    fn current(self, generation: u64) -> bool {
        self.generation.try_get_untracked() == Some(generation)
    }

    /// The file of `generation` was read (`None`: none chosen): previews it.
    pub fn loaded(
        self,
        kind: SheetKind,
        generation: u64,
        read: Result<Option<(String, String)>, String>,
    ) {
        if !self.current(generation) {
            return;
        }
        match read {
            Ok(Some((name, content))) => {
                self.file.try_set(Some((name, content.clone())));
                self.busy.try_set(true);
                leptos::task::spawn_local(async move {
                    let result = preview_sheet(kind, content).await;
                    if self.current(generation) {
                        self.busy.try_set(false);
                        match result {
                            Ok(report) => {
                                self.report.try_set(Some(report));
                            }
                            Err(err) => {
                                self.error.try_set(Some(error_text(&err)));
                            }
                        }
                    }
                });
            }
            Ok(None) => {}
            Err(message) => {
                self.error.try_set(Some(message));
            }
        }
    }

    /// "Confirmar e importar": the server checks the file again and writes
    /// it; once written, the file is forgotten so it cannot go twice.
    pub fn confirm(self, kind: SheetKind) {
        if !self.can_confirm_untracked() {
            return;
        }
        let Some((_, content)) = self.file.get_untracked() else {
            return;
        };
        let valid_only = self.valid_only.get_untracked();
        let generation = self.generation.get_untracked();
        self.busy.set(true);
        self.error.set(None);
        leptos::task::spawn_local(async move {
            let result = import_sheet(kind, content, valid_only).await;
            if !self.current(generation) {
                return;
            }
            self.busy.try_set(false);
            match result {
                Ok(report) => {
                    if let Some(written) = report.imported.filter(|n| *n > 0) {
                        let text = format!("Listo: se importaron {}.", rows_text(written));
                        self.done.try_set(Some(text));
                        self.file.try_set(None);
                    }
                    self.report.try_set(Some(report));
                }
                Err(err) => {
                    self.error.try_set(Some(error_text(&err)));
                }
            }
        });
    }
}
