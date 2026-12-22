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

/// A document that is open in the editor.
struct Document {
    /// Its path without links, as the host writes the paths of sources.
    path: PathBuf,
    text: String,
}

/// What the compiler found out about one package.
struct Analysis {
    /// Unless the packages could not be read.
    compilation: Option<Compilation>,
    /// The analysis before it, for completion after code that the latest one could not check.
    earlier: Option<Compilation>,
    /// The files that have diagnostics in the editor, by their address.
    published: BTreeSet<String>,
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

/// All documents and analyzes.
#[derive(Default)]
pub(crate) struct Workspace {
    documents: BTreeMap<String, Document>,
    /// The folder of the package of each document whose package has been read.
    roots: BTreeMap<String, PathBuf>,
    analyzes: BTreeMap<PathBuf, Analysis>,
    /// The documents whose packages have to be analyzed again.
    changed: BTreeSet<String>,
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
        }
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
        let analysis = self.analyzes.remove(&root);
        let published = analysis
            .map(|analysis| analysis.published)
            .unwrap_or_default();
        published.into_iter().map(cleared).collect()
    }

    /// Whether a document has changed since its package was analyzed.
    pub(crate) fn has_changes(&self) -> bool {
        !self.changed.is_empty()
    }

    /// Analyses the packages of the changed documents, once each, and returns the diagnostics of
    /// every file that has some or had some.
    pub(crate) fn refresh(
        &mut self,
        host: &mut impl Host,
        library: &Library,
        encoding: Encoding,
    ) -> Vec<Publication> {
        let mut done = BTreeSet::new();
        let mut publications = Vec::new();
        for uri in mem::take(&mut self.changed) {
            let Some(document) = self.documents.get(&uri) else {
                continue;
            };
            let (root, analysis, found) = match host.packages(&document.path) {
                Ok(loaded) => {
                    let root = loaded.root.clone();
                    if done.contains(&root) {
                        self.roots.insert(uri, root);
                        continue;
                    }
                    let own = own_files(&loaded);
                    let compilation = self.analyze(loaded, library, None, host);
                    let uri_of = |path: &str| self.uri_of(&own, path);
                    let shown = Shown {
                        uri_of: &uri_of,
                        encoding,
                    };
                    let found = diagnostics::of(&compilation, library, &shown);
                    (root, Some(compilation), found)
                }
                Err(Unreadable::Packages(message)) => {
                    let found =
                        BTreeMap::from([(uri.clone(), vec![diagnostics::at_start(&message)])]);
                    (document.path.clone(), None, found)
                }
            };
            done.insert(root.clone());
            self.roots.insert(uri, root.clone());
            publications.extend(self.replace(root, analysis, found));
        }
        publications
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
            },
        );
        publications
    }

    /// Compiles the packages, with the texts of the open documents, and that of `instead` instead
    /// of the one of its document.
    fn analyze(
        &self,
        loaded: Loaded,
        library: &Library,
        instead: Option<&Document>,
        host: &impl Host,
    ) -> Compilation {
        let mut packages = loaded.packages;
        for package in &mut packages {
            for source in &mut package.sources {
                let path = Path::new(&source.path);
                let mut open = instead.into_iter().chain(self.documents.values());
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
        host: &mut impl Host,
        library: &Library,
    ) -> Option<Compilation> {
        let path = self.documents.get(uri)?.path.clone();
        let loaded = host.packages(&path).ok()?;
        let instead = Document { path, text };
        Some(self.analyze(loaded, library, Some(&instead), host))
    }

    /// Compiles the package at `path`, with the open documents in place of their files.
    pub(crate) fn analyze_path(
        &self,
        path: &Path,
        host: &mut impl Host,
        library: &Library,
    ) -> Option<Compilation> {
        let loaded = host.packages(path).ok()?;
        Some(self.analyze(loaded, library, None, host))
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

    /// The latest analysis of every package.
    pub(crate) fn projects(&self) -> impl Iterator<Item = &Compilation> {
        self.analyzes
            .values()
            .filter_map(|analysis| analysis.compilation.as_ref())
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

fn cleared(uri: String) -> Publication {
    Publication {
        uri,
        diagnostics: Vec::new(),
    }
}
