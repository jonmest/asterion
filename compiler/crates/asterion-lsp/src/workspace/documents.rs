//! The documents that are open in the editor, and what the compiler found out about their
//! packages. The text in the editor is used instead of the file on the disk.

use std::collections::{BTreeMap, BTreeSet};
use std::mem;
use std::path::{Path, PathBuf};

use asterion_compile::{Compilation, Library, Origin, Package, PackedError, Source};
use asterion_span::FileId;
use serde_json::Value;

use crate::decode::Change;
use crate::diagnostics::{self, Shown};
use crate::host::{Host, Loaded, Unreadable};
use crate::text::{self, Encoding};
use crate::uri;
use crate::workspace::dependents::Dependents;

/// What the server has besides the documents: where files come from, and how it answers.
pub(crate) struct Around<'server, H> {
    pub(crate) host: &'server mut H,
    pub(crate) library: &'server Library,
    pub(crate) encoding: Encoding,
}

/// The text of a file that counts instead of the one on the disk, as for a document that is open
/// in the editor.
pub(crate) struct Document {
    /// Its path without links, as the host writes the paths of sources.
    pub(crate) path: PathBuf,
    pub(crate) text: String,
}

/// What the compiler found out about one package.
pub(super) struct Analysis {
    /// Unless the packages could not be read.
    compilation: Option<Compilation>,
    /// The analysis before it, for completion after code that the latest one could not check.
    earlier: Option<Compilation>,
    /// The files that have diagnostics in the editor, by their address.
    pub(super) published: BTreeSet<String>,
    /// What other packages can notice of it.
    seen: String,
}

/// The diagnostics of one file, which replace those that it had.
#[derive(Debug, PartialEq)]
pub(crate) struct Publication {
    pub(crate) uri: String,
    pub(crate) diagnostics: Vec<Value>,
}

/// A document whose package has been analyzed.
pub(crate) struct Analyzed<'workspace> {
    pub(crate) compilation: &'workspace Compilation,
    pub(crate) file: FileId,
}

/// A package of the workspace, and what the compiler found out about it.
pub(crate) struct Program<'workspace> {
    root: PathBuf,
    /// Its files, and those of the packages that it needs, as they are on the disk.
    pub(crate) loaded: Loaded,
    analysis: Found<'workspace>,
}

enum Found<'workspace> {
    Kept(&'workspace Compilation),
    New(Box<Compilation>),
}

impl Program<'_> {
    pub(crate) fn compilation(&self) -> &Compilation {
        match &self.analysis {
            Found::Kept(compilation) => compilation,
            Found::New(compilation) => compilation,
        }
    }
}

/// All documents and analyzes.
#[derive(Default)]
pub(crate) struct Workspace {
    pub(super) documents: BTreeMap<String, Document>,
    /// The folder of the package of each document whose package has been read.
    pub(super) roots: BTreeMap<String, PathBuf>,
    pub(super) analyzes: BTreeMap<PathBuf, Analysis>,
    /// The documents whose packages have to be analyzed again.
    pub(super) changed: BTreeSet<String>,
    /// Those of them after whose change the packages that use theirs are checked in any case.
    pub(super) saved: BTreeSet<String>,
    pub(super) dependents: Dependents,
    /// The folder with the sources of the standard library, whose files are not analyzed.
    pub(crate) library: Option<PathBuf>,
}

impl Workspace {
    pub(crate) fn open(&mut self, uri: String, text: String, host: &mut impl Host) {
        let Some(path) = uri::to_path(&uri) else {
            return;
        };
        let path = host.real_path(&path);
        // A file of the standard library is shown, but it is no program of its own.
        if self
            .library
            .as_ref()
            .is_some_and(|folder| path.starts_with(folder))
        {
            return;
        }
        self.documents.insert(uri.clone(), Document { path, text });
        self.changed.insert(uri);
    }

    /// Applies changes to a document, each to the text after the one before.
    pub(crate) fn change(&mut self, uri: &str, changes: Vec<Change>, encoding: Encoding) {
        let Some(document) = self.documents.get_mut(uri) else {
            return;
        };
        for change in changes {
            match change.range {
                Some(range) => {
                    let range = text::text_range(&document.text, range, encoding);
                    let range = usize::from(range.start())..usize::from(range.end());
                    if document.text.get(range.clone()).is_some() {
                        document.text.replace_range(range, &change.text);
                    }
                }
                None => document.text = change.text,
            }
        }
        self.changed.insert(uri.to_owned());
    }

    /// Analyses the package of a saved document again, as files that are not open may have
    /// changed as well.
    pub(crate) fn save(&mut self, uri: &str) {
        if self.documents.contains_key(uri) {
            self.changed.insert(uri.to_owned());
            self.saved.insert(uri.to_owned());
        }
    }

    /// Analyses all packages again, because files changed on the disk. For those that are open, the
    /// text in the editor counts, so nothing is new.
    pub(crate) fn files_changed(&mut self, uris: &[String]) {
        if uris.iter().all(|uri| self.documents.contains_key(uri)) {
            return;
        }
        self.changed.extend(self.documents.keys().cloned());
        self.saved.extend(self.documents.keys().cloned());
    }

    /// Forgets a document. Its package is analyzed again with the file on the disk if another of
    /// its documents is open; otherwise its diagnostics are removed.
    pub(crate) fn close(&mut self, uri: &str) -> Vec<Publication> {
        self.documents.remove(uri);
        self.changed.remove(uri);
        let Some(root) = self.roots.remove(uri) else {
            return Vec::new();
        };
        let others = self.roots.iter().filter(|(_, other)| **other == root);
        if let Some((other, _)) = others.map(|(other, root)| (other.clone(), root)).next() {
            self.changed.insert(other);
            return Vec::new();
        }
        self.leave(&root)
    }

    /// Forgets the package at `root`, of which no document is open any more, and removes its
    /// diagnostics.
    fn leave(&mut self, root: &Path) -> Vec<Publication> {
        let mut publications = self.forget_dependents(root);
        if self.dependents.has_reason(root) {
            // It is still shown, because it uses a package that is open.
            return publications;
        }
        let analysis = self.analyzes.remove(root);
        let published = analysis.into_iter().flat_map(|analysis| analysis.published);
        publications.extend(published.map(cleared));
        publications
    }

    /// Whether a document has changed since its package was analyzed.
    pub(crate) fn has_changes(&self) -> bool {
        !self.changed.is_empty()
    }

    /// Analyses the packages of the changed documents, once each, and returns the diagnostics of
    /// every file that has some or had some. Packages that use them have to wait.
    pub(crate) fn refresh(&mut self, around: &mut Around<'_, impl Host>) -> Vec<Publication> {
        let mut done = BTreeSet::new();
        let mut publications = Vec::new();
        let saved = mem::take(&mut self.saved);
        for uri in mem::take(&mut self.changed) {
            let Some(document) = self.documents.get(&uri) else {
                continue;
            };
            let path = document.path.clone();
            let loaded = around.host.packages(&path);
            let root = match &loaded {
                Ok(loaded) => loaded.root.clone(),
                Err(_) => path.clone(),
            };
            let before = self.roots.insert(uri.clone(), root.clone());
            if let Some(before) = before.filter(|before| *before != root)
                && !self.roots.values().any(|open| *open == before)
            {
                // The file belongs to another package now, or its own cannot be read.
                publications.extend(self.leave(&before));
            }
            if !done.insert(root.clone()) {
                continue;
            }
            let seen = |workspace: &Self| {
                let analysis = workspace.analyzes.get(&root);
                analysis.map(|analysis| analysis.seen.clone())
            };
            let before = seen(self);
            publications.extend(self.analyze_shown(&uri, loaded, around));
            let is_other = before.is_some() && before != seen(self);
            if is_other || saved.contains(&uri) {
                self.wait_for_dependents(&root, &path, around.host);
            }
        }
        publications
    }

    /// Analyses the package at `path`, which is not open, and returns its diagnostics.
    pub(super) fn check(
        &mut self,
        path: &Path,
        around: &mut Around<'_, impl Host>,
    ) -> Vec<Publication> {
        let loaded = around.host.packages(path);
        self.analyze_shown(&uri::from_path(path), loaded, around)
    }

    /// Analyses a package that was read for the file at `uri`, and returns its diagnostics.
    fn analyze_shown(
        &mut self,
        uri: &str,
        loaded: Result<Loaded, Unreadable>,
        around: &Around<'_, impl Host>,
    ) -> Vec<Publication> {
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(Unreadable::Packages(message)) => {
                let found = vec![diagnostics::at_start(&message)];
                let root = self.roots.get(uri).cloned();
                let root = root.or_else(|| uri::to_path(uri)).unwrap_or_default();
                return self.replace(root, None, BTreeMap::from([(uri.to_owned(), found)]));
            }
        };
        let root = loaded.root.clone();
        self.dependents.done(&root);
        let own = own_files(&loaded);
        let compilation = self.analyze(loaded, around.library, &[], around.host);
        let uri_of = |path: &str| self.uri_of(&own, path);
        let shown = Shown {
            uri_of: &uri_of,
            encoding: around.encoding,
        };
        let found = diagnostics::of(&compilation, around.library, &shown);
        self.replace(root, Some(compilation), found)
    }

    /// Keeps a new analysis, and says which files have which diagnostics now.
    fn replace(
        &mut self,
        root: PathBuf,
        compilation: Option<Compilation>,
        found: BTreeMap<String, Vec<Value>>,
    ) -> Vec<Publication> {
        let (before, earlier) = match self.analyzes.remove(&root) {
            Some(analysis) => (analysis.published, analysis.compilation),
            None => (BTreeSet::new(), None),
        };
        let gone = before.into_iter().filter(|uri| !found.contains_key(uri));
        let mut publications: Vec<_> = gone.map(cleared).collect();
        let published = found.keys().cloned().collect();
        let seen = compilation.as_ref().map(Compilation::seen_by_others);
        publications.extend(
            found
                .into_iter()
                .map(|(uri, diagnostics)| Publication { uri, diagnostics }),
        );
        self.analyzes.insert(
            root,
            Analysis {
                compilation,
                earlier,
                published,
                seen: seen.unwrap_or_default(),
            },
        );
        publications
    }

    /// Compiles the packages, with the texts of the open documents, and those of `instead` before
    /// them.
    pub(crate) fn analyze(
        &self,
        loaded: Loaded,
        library: &Library,
        instead: &[Document],
        host: &impl Host,
    ) -> Compilation {
        let mut packages = loaded.packages;
        for package in &mut packages {
            for source in &mut package.sources {
                let path = Path::new(&source.path);
                let mut open = instead.iter().chain(self.documents.values());
                if let Some(document) = open.find(|document| document.path == path) {
                    source.text.clone_from(&document.text);
                }
            }
        }
        let one_of = |package: &Package| {
            let mut sources = package.sources.iter();
            let source = sources.find(|source| source.origin == Origin::Source)?;
            Some(Source {
                path: source.path.clone(),
                module: source.module.clone(),
                text: String::new(),
                origin: source.origin,
            })
        };
        let known: Vec<Option<Source>> = packages.iter().map(one_of).collect();
        let packed = |package: usize, path: &str| match known.get(package) {
            Some(Some(source)) => host.packed(source, path),
            Some(None) | None => Err(PackedError::NoFiles),
        };
        asterion_compile::analyze_with(library, packages, &packed)
    }

    /// The package of a document analyzed with another text for it, which is not kept and whose
    /// diagnostics are not shown.
    pub(crate) fn analyze_instead(
        &self,
        uri: &str,
        text: String,
        around: &mut Around<'_, impl Host>,
    ) -> Option<Compilation> {
        let path = self.documents.get(uri)?.path.clone();
        let loaded = around.host.packages(&path).ok()?;
        let instead = [Document { path, text }];
        Some(self.analyze(loaded, around.library, &instead, around.host))
    }

    /// The analyzes of the packages at `paths`, once each, without those whose files do not have
    /// the text `name` anywhere. The one that is there is used if it is of the texts that are there
    /// now.
    pub(crate) fn programs(
        &self,
        paths: &[PathBuf],
        name: &str,
        around: &mut Around<'_, impl Host>,
    ) -> Vec<Program<'_>> {
        let mut found: Vec<Program<'_>> = Vec::new();
        for path in paths {
            let Ok(loaded) = around.host.packages(path) else {
                continue;
            };
            let root = loaded.root.clone();
            if found.iter().any(|program| program.root == root) || !self.mentions(&loaded, name) {
                continue;
            }
            let is_new =
                self.roots.values().any(|open| *open == root) && !self.dependents.is_waiting(&root);
            let kept = self.analyzes.get(&root).filter(|_| is_new);
            let kept = kept.and_then(|kept| kept.compilation.as_ref());
            let analysis = match kept {
                Some(compilation) => Found::Kept(compilation),
                None => Found::New(Box::new(self.analyze(
                    loaded.clone(),
                    around.library,
                    &[],
                    around.host,
                ))),
            };
            found.push(Program {
                root,
                loaded,
                analysis,
            });
        }
        found
    }

    fn mentions(&self, loaded: &Loaded, name: &str) -> bool {
        let mut sources = loaded.packages.iter().flat_map(|package| &package.sources);
        sources.any(|source| {
            let open = self.text_at(Path::new(&source.path));
            open.unwrap_or(&source.text).contains(name)
        })
    }

    /// The document in a compilation of its package.
    pub(crate) fn find<'analysis>(
        &self,
        uri: &str,
        compilation: &'analysis Compilation,
    ) -> Option<Analyzed<'analysis>> {
        let document = self.documents.get(uri)?;
        let mut files = compilation.files.iter();
        let (file, _) = files.find(|(_, file)| Path::new(file.path()) == document.path)?;
        Some(Analyzed { compilation, file })
    }

    /// The address of a file of the package: that of its document if it is open.
    fn uri_of(&self, own: &BTreeSet<PathBuf>, path: &str) -> Option<String> {
        let path = Path::new(path);
        if !own.contains(path) {
            return None;
        }
        let open = self
            .documents
            .iter()
            .find(|(_, document)| document.path == path);
        Some(open.map_or_else(|| uri::from_path(path), |(uri, _)| uri.clone()))
    }

    /// The analysis of the package of a document, and the document in it.
    pub(crate) fn analyzed(&self, uri: &str) -> Option<Analyzed<'_>> {
        self.analyses(uri).into_iter().next()
    }

    /// The latest analysis of the package of a document and the one before it, which may be of
    /// texts that have changed since.
    pub(crate) fn analyses(&self, uri: &str) -> Vec<Analyzed<'_>> {
        let analysis = self.roots.get(uri).and_then(|root| self.analyzes.get(root));
        let compilations = analysis
            .into_iter()
            .flat_map(|analysis| [&analysis.compilation, &analysis.earlier]);
        let found = compilations
            .flatten()
            .filter_map(|compilation| self.find(uri, compilation));
        found.collect()
    }

    /// The address of a file that the compilation of a document read.
    pub(crate) fn address(&self, path: &str) -> String {
        let path = Path::new(path);
        let open = self
            .documents
            .iter()
            .find(|(_, document)| document.path == path);
        open.map_or_else(|| uri::from_path(path), |(uri, _)| uri.clone())
    }

    /// The paths of the open documents.
    pub(crate) fn open_paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.documents.values().map(|document| &document.path)
    }

    /// The text of the open document with this path.
    pub(crate) fn text_at(&self, path: &Path) -> Option<&str> {
        let mut documents = self.documents.values();
        let document = documents.find(|document| document.path == path)?;
        Some(&document.text)
    }

    /// The text of an open document.
    pub(crate) fn text(&self, uri: &str) -> Option<&str> {
        self.documents
            .get(uri)
            .map(|document| document.text.as_str())
    }
}

/// The files of the package that a file belongs to.
fn own_files(loaded: &Loaded) -> BTreeSet<PathBuf> {
    let own = loaded.packages.first().into_iter();
    let sources = own.flat_map(|package| &package.sources);
    sources.map(|source| PathBuf::from(&source.path)).collect()
}

/// Removes the diagnostics of a file.
pub(super) fn cleared(uri: String) -> Publication {
    Publication {
        uri,
        diagnostics: Vec::new(),
    }
}
