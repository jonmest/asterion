//! The checked code of each declaration, for hints in the language server.

use asterion_check::Checked;
use asterion_resolve::Body;
use asterion_span::{FileId, ItemId, Symbol};

use crate::compilation::Compilation;

/// One declaration with code, and what the checker found out about it.
pub struct Code<'analysis> {
    /// The declaration.
    pub item: ItemId,
    /// Its code.
    pub body: &'analysis Body,
    /// The types that checking found.
    pub checked: &'analysis Checked,
    /// Whether it is a test.
    pub test: bool,
}

impl Compilation {
    /// The declarations of `file` that have code, with their types. Empty unless the compilation
    /// was made with [`analyze`](crate::analyze).
    #[must_use]
    pub fn code(&self, file: FileId) -> Vec<Code<'_>> {
        let Some(kept) = &self.index.kept else {
            return Vec::new();
        };
        let bodies = kept
            .resolution
            .bodies()
            .filter(|(item, _, _)| item.file == file);
        let found = bodies.filter_map(|(item, body, test)| {
            let checked = kept.checked.get(&item)?;
            Some(Code {
                item,
                body,
                checked,
                test,
            })
        });
        found.collect()
    }

    /// The text of a name, if the analysis kept its names.
    #[must_use]
    pub fn name(&self, symbol: Symbol) -> Option<String> {
        let kept = self.index.kept.as_ref()?;
        Some(kept.symbols.text(symbol))
    }
}
