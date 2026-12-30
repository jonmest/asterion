//! What is known of the new library.

use std::collections::BTreeMap;

use asterion_compile::Source;
use asterion_doc::ModuleText;

/// The module that every program knows, and what the table calls it.
const PRELUDE: &str = "prelude";
const CORE: &str = "std/core";

/// How code writes a function of the new library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Written {
    /// With this type before it, because nothing can import it: `Date.parse(text)`.
    WithType(String),
    /// With its module before it, or imported: `json.decode(text)`.
    WithModule,
    /// The library does not say it, because the function is not there yet.
    Unknown,
}

/// The names of the modules that programs can import, and what they are written with.
#[derive(Debug, Default)]
pub(crate) struct NewLibrary {
    modules: BTreeMap<String, BTreeMap<String, Written>>,
}

impl NewLibrary {
    pub(crate) fn read(sources: &[Source]) -> Self {
        let texts = sources.iter().map(|source| ModuleText {
            package: "std",
            path: &source.module,
            text: &source.text,
        });
        let mut library = Self::default();
        for module in asterion_doc::read(&texts.collect::<Vec<_>>()) {
            let names = module.items.iter().map(|item| {
                let written = item.is_written_with();
                let written =
                    written.map_or(Written::WithModule, |ty| Written::WithType(ty.to_owned()));
                (item.name.clone(), written)
            });
            library.modules.insert(module.path.clone(), names.collect());
        }
        library
    }

    /// Whether every module knows a name of the library, such as `Array`.
    pub(crate) fn is_known(&self, name: &str) -> bool {
        let known = self.modules.get(PRELUDE);
        known.is_some_and(|names| names.contains_key(name))
    }

    /// Whether programs can import a module.
    pub(crate) fn has(&self, module: &str) -> bool {
        self.modules.contains_key(module)
    }

    pub(crate) fn written(&self, module: &str, name: &str) -> Written {
        let module = if is_everywhere(module) {
            PRELUDE
        } else {
            module
        };
        let names = self.modules.get(module);
        let written = names.and_then(|names| names.get(name));
        written.cloned().unwrap_or(Written::Unknown)
    }
}

/// Whether every module knows what `module` has, without an import.
pub(crate) fn is_everywhere(module: &str) -> bool {
    module == PRELUDE || module == CORE
}
