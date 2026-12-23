//! Resolves small programs that are written as text.

use std::fmt::Write;
use std::ops::Range;

use asterion_diag::{Diagnostics, ErrorReported, Location, Severity};
use asterion_resolve::{
    Body, ItemTree, ModuleScope, Modules, Names, Program, Signature, SourceMap,
};
use asterion_span::{FileId, ItemId, SourceFiles, SymbolTable, TextRange};
use asterion_syntax::ast::{AstNode, SourceFile};

const PRELUDE: &str = "
pub type Option[T] = | Some(T) | None
pub type Result[T, E] = | Ok(T) | Err(E)
pub type List[T] = | Empty | Link(T, List[T])
pub fn empty() -> List[i32] { Empty }
pub effect Fail[X] { fn raise(error: X) -> Never }
pub type Array[T] = | Elements
pub trait Eq {}
pub trait Ord {}
pub type Ordering = | Less | Equal | Greater
pub trait Debug {}
pub trait Display {}
pub trait Add {}
pub trait Show { fn show(self) -> String }
pub fn assert(condition: Bool) -> Unit { if condition { () } }
";

/// One file after all steps.
pub(crate) struct File {
    pub(crate) id: FileId,
    path: String,
    source: SourceFile,
    map: SourceMap,
    syntax_error: Option<ErrorReported>,
    pub(crate) tree: ItemTree,
}

/// A declaration and what its names mean.
pub(crate) struct Resolved {
    pub(crate) id: ItemId,
    pub(crate) signature: Signature,
    pub(crate) body: Option<Body>,
}

/// A program and everything that was found out about it.
pub(crate) struct Project {
    pub(crate) symbols: SymbolTable,
    sources: SourceFiles,
    pub(crate) files: Vec<File>,
    modules: Modules,
    pub(crate) scopes: Vec<ModuleScope>,
    pub(crate) diagnostics: Diagnostics,
    pub(crate) results: Vec<Resolved>,
}

impl Project {
    /// Files start with a line such as `//! file: domain/order`. Text without one is `main`.
    pub(crate) fn new(text: &str) -> Self {
        let mut project = Self {
            symbols: SymbolTable::default(),
            sources: SourceFiles::default(),
            files: Vec::new(),
            modules: Modules::default(),
            scopes: Vec::new(),
            diagnostics: Diagnostics::default(),
            results: Vec::new(),
        };
        project.add_file("prelude", PRELUDE);
        let text = if text.starts_with("//! file: ") {
            text.to_owned()
        } else {
            format!("//! file: main\n{text}")
        };
        for file in text.split("//! file: ").skip(1) {
            let (path, text) = file.split_once('\n').unwrap();
            project.add_file(path, text);
        }
        project.resolve();
        project
    }

    fn add_file(&mut self, path: &str, text: &str) {
        let id = self.sources.add(path, text);
        let parsed = asterion_syntax::parse(text);
        let mut syntax_error = None;
        for error in parsed.errors() {
            syntax_error = Some(self.diagnostics.error(error.report(id)));
        }
        let source = SourceFile::cast(parsed.syntax()).unwrap();
        if path != "prelude" {
            self.modules.insert(path, id);
        }
        self.files.push(File {
            id,
            path: path.to_owned(),
            map: SourceMap::new(&source, id, &self.symbols),
            tree: asterion_resolve::item_tree(&source, id, &self.symbols),
            source,
            syntax_error,
        });
    }

    fn resolve(&mut self) {
        let files = &self.files;
        let find = |id| &files.iter().find(|file| file.id == id).unwrap().tree;
        self.modules.pass_on(&find, &self.symbols);
        let program = Program {
            symbols: &self.symbols,
            modules: &self.modules,
            trees: &find,
            mentions: &|_, _| true,
        };
        let mut found = vec![asterion_resolve::import_cycles(&program)];
        for file in files {
            let (scope, diagnostics) = asterion_resolve::module_scope(file.id, &program);
            found.push(diagnostics);
            found.push(asterion_resolve::unused_imports(
                &file.source,
                &file.tree,
                &scope,
                &program,
            ));
            self.scopes.push(scope);
        }
        for (file, own) in files.iter().zip(&self.scopes) {
            let names = Names {
                program,
                own,
                prelude: (file.path != "prelude").then(|| &self.scopes[0]),
            };
            let declarations = asterion_resolve::declarations(&file.source, file.id, &self.symbols);
            for declaration in declarations {
                let (signature, problems) =
                    asterion_resolve::signature(&declaration, &names, file.syntax_error);
                let (body, more) = asterion_resolve::body(&declaration, &names, file.syntax_error);
                found.extend([problems, more]);
                self.results.push(Resolved {
                    id: declaration.id,
                    signature,
                    body,
                });
            }
        }
        let diagnostics = found.iter().flat_map(Diagnostics::iter);
        for diagnostic in diagnostics {
            let report = diagnostic.report().clone();
            match diagnostic.severity() {
                Severity::Error => {
                    self.diagnostics.error(report);
                }
                Severity::Warning => self.diagnostics.warning(report),
                Severity::InternalError => panic!("{}", report.message()),
            }
        }
    }

    /// The diagnostics as `main:3 error[MOD-24] orders: there is no ...`, sorted by place.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for diagnostic in self.diagnostics.iter() {
            let report = diagnostic.report();
            let (file, range) = self.position(report.location());
            let source = &self.sources[file];
            let start = source.line_column(range.start());
            let code = source.text().get(Range::<usize>::from(range)).unwrap();
            let mut text = format!(
                "{}[{}] `{}`: {}",
                diagnostic.severity(),
                report.rule().unwrap(),
                code.lines().next().unwrap_or_default(),
                report.message()
            );
            for note in report.notes() {
                write!(text, " ({note})").unwrap();
            }
            for hint in report.hints() {
                write!(text, " (hint: {})", hint.message).unwrap();
            }
            for label in report.labels() {
                let (file, range) = self.position(label.location);
                let line = self.sources[file].line_column(range.start()).line;
                let path = self.sources[file].path();
                write!(text, " [{path}:{line}: {}]", label.message).unwrap();
            }
            problems.push((source.path(), start, text));
        }
        problems.sort();
        let lines = problems.into_iter();
        lines
            .map(|(path, start, text)| format!("{path}:{} {text}", start.line))
            .collect()
    }

    fn position(&self, location: Location) -> (FileId, TextRange) {
        match location {
            Location::Text(span) => (span.file, span.range),
            Location::Node(anchor) => {
                let file = anchor.item.file;
                let found = self.files.iter().find(|other| other.id == file).unwrap();
                (file, found.map.find(anchor).unwrap())
            }
        }
    }
}
