//! What the compiler found out about packages, and about the text that the editor has now.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use asterion_compile::{Compilation, Library, Origin, Package, PackedError, Source};
use asterion_span::FileId;

use crate::host::{Host, Loaded, Role};
use crate::workspace::library::Depth;
use crate::workspace::{Around, Document, Workspace};

/// What the compiler made of a package.
#[derive(Default)]
pub(crate) struct Compiled {
    pub(crate) compilation: Compilation,
    /// The standard library that it was compiled with, unless that is the one of the server.
    pub(super) library: Option<Rc<Library>>,
    pub(super) role: Role,
    /// The folder of a standard library that is open itself.
    pub(super) root: PathBuf,
    /// Whether files that did not change have to be checked again, because a declaration changed
    /// that they may use.
    pub(super) is_behind: bool,
}

impl Compiled {
    /// The standard library that belongs to it. `brought` is the one of the server.
    pub(crate) fn library<'library>(
        &'library self,
        brought: &'library Library,
    ) -> &'library Library {
        self.library.as_deref().unwrap_or(brought)
    }
}

/// What the compiler found out about one package.
pub(super) struct Analysis {
    /// Unless the packages could not be read.
    pub(super) latest: Option<Compiled>,
    /// The analysis before it, for completion after code that the latest one could not check.
    pub(super) earlier: Option<Compiled>,
    /// The files that have diagnostics in the editor, by their address.
    pub(super) published: BTreeSet<String>,
    /// What other packages can notice of it.
    pub(super) seen: String,
}

/// A document whose package has been analyzed.
pub(crate) struct Analyzed<'workspace> {
    pub(crate) compilation: &'workspace Compilation,
    pub(crate) file: FileId,
    compiled: &'workspace Compiled,
}

impl<'workspace> Analyzed<'workspace> {
    /// The standard library that belongs to the analysis. `brought` is the one of the server.
    pub(crate) fn library<'library>(&self, brought: &'library Library) -> &'library Library
    where
        'workspace: 'library,
    {
        self.compiled.library(brought)
    }

    pub(crate) fn role(&self) -> Role {
        self.compiled.role
    }
}

/// A package of the workspace, and what the compiler found out about it.
pub(crate) struct Program<'workspace> {
    root: PathBuf,
    /// Its files, and those of the packages that it needs, as they are on the disk.
    pub(crate) loaded: Loaded,
    analysis: Found<'workspace>,
}

enum Found<'workspace> {
    Kept(&'workspace Compiled),
    New(Box<Compiled>),
}

impl Program<'_> {
    pub(crate) fn compilation(&self) -> &Compilation {
        &self.compiled().compilation
    }

    pub(crate) fn compiled(&self) -> &Compiled {
        match &self.analysis {
            Found::Kept(compiled) => compiled,
            Found::New(compiled) => compiled,
        }
    }
}

impl Workspace {
    /// Compiles the packages, with the texts of the open documents, and those of `instead` before
    /// them.
    pub(crate) fn analyze(
        &self,
        loaded: Loaded,
        instead: &[Document],
        depth: Depth,
        around: &Around<'_, impl Host>,
    ) -> Compiled {
        let Loaded {
            root,
            mut packages,
            role,
        } = loaded;
        for package in &mut packages {
            for source in &mut package.sources {
                let path = Path::new(&source.path);
                let mut open = instead.iter().chain(self.documents.values());
                if let Some(document) = open.find(|document| document.path == path) {
                    source.text.clone_from(&document.text);
                }
            }
        }
        if role != Role::Program {
            let sources = packages.into_iter().flat_map(|package| package.sources);
            let compiled = self.analyze_library(&root, sources.collect(), depth, around.library);
            return Compiled { role, ..compiled };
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
            Some(Some(source)) => around.host.packed(source, path),
            Some(None) | None => Err(PackedError::NoFiles),
        };
        Compiled {
            compilation: asterion_compile::analyze_with(around.library, packages, &packed),
            ..Compiled::default()
        }
    }

    /// The package of a document analyzed with another text for it, which is not kept and whose
    /// diagnostics are not shown.
    pub(crate) fn analyze_instead(
        &self,
        uri: &str,
        text: String,
        around: &mut Around<'_, impl Host>,
    ) -> Option<Compiled> {
        let path = self.documents.get(uri)?.path.clone();
        let loaded = around.host.packages(&path).ok()?;
        let instead = [Document { path, text }];
        Some(self.analyze(loaded, &instead, Depth::Changed, around))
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
            // That of a library only knows the files that are open.
            let is_whole = loaded.role == Role::Program;
            let kept = self.analyzes.get(&root).filter(|_| is_new && is_whole);
            let kept = kept.and_then(|kept| kept.latest.as_ref());
            let analysis = match kept {
                Some(compiled) => Found::Kept(compiled),
                None => Found::New(Box::new(self.analyze(
                    loaded.clone(),
                    &[],
                    Depth::Whole,
                    around,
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
        compiled: &'analysis Compiled,
    ) -> Option<Analyzed<'analysis>> {
        let document = self.documents.get(uri)?;
        let compilation = &compiled.compilation;
        let mut files = compilation.files.iter();
        let (file, _) = files.find(|(_, file)| Path::new(file.path()) == document.path)?;
        Some(Analyzed {
            compilation,
            file,
            compiled,
        })
    }

    /// The analysis of the package of a document, and the document in it.
    pub(crate) fn analyzed(&self, uri: &str) -> Option<Analyzed<'_>> {
        self.analyses(uri).into_iter().next()
    }

    /// The latest analysis of the package of a document and the one before it, which may be of
    /// texts that have changed since.
    pub(crate) fn analyses(&self, uri: &str) -> Vec<Analyzed<'_>> {
        let analysis = self.roots.get(uri).and_then(|root| self.analyzes.get(root));
        let compiled = analysis
            .into_iter()
            .flat_map(|analysis| [&analysis.latest, &analysis.earlier]);
        let found = compiled
            .flatten()
            .filter_map(|compiled| self.find(uri, compiled));
        found.collect()
    }
}
