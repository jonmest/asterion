//! The packages that use a changed one. They are checked after it, one at a time, so that the
//! errors that a change makes elsewhere are shown as well.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::host::{Host, Loaded};
use crate::workspace::{Around, Depth, Publication, Workspace, documents};

/// Which packages still have to be checked, and why they are checked at all.
#[derive(Default)]
pub(crate) struct Dependents {
    /// The folder of each package that has to be checked, with a path in it.
    waiting: BTreeMap<PathBuf, PathBuf>,
    /// The packages that a package is checked for, because they changed and it uses them.
    reasons: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

impl Dependents {
    /// Forgets the changed package at `root`, and returns the packages that nothing else is a
    /// reason to check.
    fn forget(&mut self, root: &Path) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        for (dependent, reasons) in &mut self.reasons {
            if reasons.remove(root) && reasons.is_empty() {
                gone.push(dependent.clone());
            }
        }
        for dependent in &gone {
            self.reasons.remove(dependent);
            self.waiting.remove(dependent);
        }
        gone
    }

    /// Whether a package is checked for another one.
    pub(super) fn has_reason(&self, root: &Path) -> bool {
        self.reasons.contains_key(root)
    }

    pub(super) fn is_waiting(&self, root: &Path) -> bool {
        self.waiting.contains_key(root)
    }

    fn add(&mut self, root: PathBuf, path: PathBuf) {
        self.waiting.insert(root, path);
    }

    /// Notes that a package was checked.
    pub(super) fn done(&mut self, root: &Path) {
        self.waiting.remove(root);
    }
}

impl Workspace {
    /// Notes the packages that use the one at `root`, which has the file at `path`.
    pub(super) fn wait_for_dependents(&mut self, root: &Path, path: &Path, host: &mut impl Host) {
        for file in host.workspace_files(path) {
            let Ok(loaded) = host.packages(&file) else {
                continue;
            };
            if uses(&loaded, root) {
                let reasons = &mut self.dependents.reasons;
                let reasons = reasons.entry(loaded.root.clone()).or_default();
                reasons.insert(root.to_owned());
                self.dependents.add(loaded.root, file);
            }
        }
    }

    /// Checks one of the packages that use a changed one, and says which files have which
    /// diagnostics now. `None` if none is left.
    pub(crate) fn check_dependent(
        &mut self,
        around: &mut Around<'_, impl Host>,
    ) -> Option<Vec<Publication>> {
        let (_, path) = self.dependents.waiting.pop_first()?;
        Some(self.check(&path, Depth::Changed, around))
    }

    /// Checks the package of a document now if it waits.
    pub(crate) fn check_if_waiting(
        &mut self,
        uri: &str,
        around: &mut Around<'_, impl Host>,
    ) -> Vec<Publication> {
        let root = self.roots.get(uri);
        let path = root.and_then(|root| self.dependents.waiting.remove(root));
        path.map_or_else(Vec::new, |path| self.check(&path, Depth::Changed, around))
    }

    /// Removes the diagnostics of the packages that were only checked for the one at `root`, which
    /// is not open any more.
    pub(super) fn forget_dependents(&mut self, root: &Path) -> Vec<Publication> {
        let mut publications = Vec::new();
        for dependent in self.dependents.forget(root) {
            if self.roots.values().any(|open| *open == dependent) {
                continue;
            }
            let analysis = self.analyzes.remove(&dependent);
            let published = analysis.into_iter().flat_map(|analysis| analysis.published);
            publications.extend(published.map(documents::cleared));
        }
        publications
    }
}

/// Whether the packages of a program have the one at `root`, besides the first one.
fn uses(loaded: &Loaded, root: &Path) -> bool {
    let others = loaded.packages.iter().skip(1);
    let mut sources = others.flat_map(|package| &package.sources);
    sources.any(|source| Path::new(&source.path).starts_with(root))
}
