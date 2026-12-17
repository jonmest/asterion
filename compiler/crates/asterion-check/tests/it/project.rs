//! Checks small programs that are written as text.

use std::fmt::Write;
use std::ops::Range;

use asterion_check::{Checked, Context, Implementations};
use asterion_diag::{Diagnostics, ErrorReported, Location, Severity};
use asterion_resolve::{
    Body, Declaration, ItemTree, ModuleScope, Modules, Names, Program, Signature, SourceMap,
};
use asterion_span::{FileId, ItemId, SourceFiles, SymbolTable, TextRange};
use asterion_syntax::ast::{AstNode, SourceFile};

pub(crate) const PRELUDE: &str = include_str!("../../../../../stdlib/src/prelude.ast");
const LIBRARY: [(&str, &str); 16] = [
    (
        "std/array",
        include_str!("../../../../../stdlib/src/array.ast"),
    ),
    (
        "std/list",
        include_str!("../../../../../stdlib/src/list.ast"),
    ),
    ("std/map", include_str!("../../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../../stdlib/src/set.ast")),
    (
        "std/console",
        include_str!("../../../../../stdlib/src/console.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../../stdlib/src/string.ast"),
    ),
    (
        "std/number",
        include_str!("../../../../../stdlib/src/number.ast"),
    ),
    ("std/i8", include_str!("../../../../../stdlib/src/i8.ast")),
    ("std/i16", include_str!("../../../../../stdlib/src/i16.ast")),
    ("std/i32", include_str!("../../../../../stdlib/src/i32.ast")),
    ("std/i64", include_str!("../../../../../stdlib/src/i64.ast")),
    ("std/u8", include_str!("../../../../../stdlib/src/u8.ast")),
    ("std/u16", include_str!("../../../../../stdlib/src/u16.ast")),
    ("std/u32", include_str!("../../../../../stdlib/src/u32.ast")),
    ("std/u64", include_str!("../../../../../stdlib/src/u64.ast")),
    (
        "std/usize",
        include_str!("../../../../../stdlib/src/usize.ast"),
    ),
];

struct File {
    id: FileId,
    map: SourceMap,
    tree: ItemTree,
    declarations: Vec<Declaration>,
    syntax_error: Option<ErrorReported>,
}

/// The code of a declaration, and what the checker found out about it.
pub(crate) struct CheckedBody {
    pub(crate) item: ItemId,
    pub(crate) body: Body,
    pub(crate) checked: Checked,
}

/// A program and everything that was found out about it.
pub(crate) struct Project {
    pub(crate) symbols: SymbolTable,
    sources: SourceFiles,
    files: Vec<File>,
    diagnostics: Vec<Diagnostics>,
    pub(crate) bodies: Vec<CheckedBody>,
}

impl Project {
    /// Files start with a line such as `//! file: domain/order`. Text without one is `main`.
    pub(crate) fn new(text: &str) -> Self {
        let mut project = Self {
            symbols: SymbolTable::default(),
            sources: SourceFiles::default(),
            files: Vec::new(),
            diagnostics: Vec::new(),
            bodies: Vec::new(),
        };
        let mut modules = Modules::default();
        modules.add_to_library(project.add_file("prelude", PRELUDE));
        for (path, text) in LIBRARY {
            project.add_module(path, text, &mut modules);
        }
        let text = if text.starts_with("//! file: ") {
            text.to_owned()
        } else {
            format!("//! file: main\n{text}")
        };
        for file in text.split("//! file: ").skip(1) {
            let (path, text) = file.split_once('\n').unwrap();
            project.add_module(path, text, &mut modules);
        }
        project.check(&modules);
        project
    }

    fn add_module(&mut self, path: &str, text: &str, modules: &mut Modules) {
        let id = self.add_file(path, text);
        modules.insert(path, id);
        if path.starts_with("std/") {
            modules.add_to_library(id);
        }
    }

    fn add_file(&mut self, path: &str, text: &str) -> FileId {
        let id = self.sources.add(path, text);
        let parsed = asterion_syntax::parse(text);
        let mut diagnostics = Diagnostics::default();
        let mut syntax_error = None;
        for error in parsed.errors() {
            syntax_error = Some(diagnostics.error(error.report(id)));
        }
        self.diagnostics.push(diagnostics);
        let source = SourceFile::cast(parsed.syntax()).unwrap();
        self.files.push(File {
            id,
            map: SourceMap::new(&source, id, &self.symbols),
            tree: asterion_resolve::item_tree(&source, id, &self.symbols),
            declarations: asterion_resolve::declarations(&source, id, &self.symbols),
            syntax_error,
        });
        id
    }

    fn check(&mut self, modules: &Modules) {
        let files = &self.files;
        let find = |id| &files.iter().find(|file| file.id == id).unwrap().tree;
        let program = Program {
            symbols: &self.symbols,
            modules,
            trees: &find,
        };
        let (scopes, problems) = module_scopes(files, &program);
        self.diagnostics.extend(problems);
        let names = |index: usize| Names {
            program,
            own: &scopes[index],
            prelude: (files[index].id != files[0].id).then(|| &scopes[0]),
        };
        let mut signatures: Vec<(ItemId, Signature)> = Vec::new();
        let mut bodies = Vec::new();
        for (index, file) in files.iter().enumerate() {
            for declaration in &file.declarations {
                let names = names(index);
                let (signature, problems) =
                    asterion_resolve::signature(declaration, &names, file.syntax_error);
                let (body, more) = asterion_resolve::body(declaration, &names, file.syntax_error);
                self.diagnostics.extend([problems, more]);
                signatures.push((declaration.id, signature));
                bodies.push((index, declaration.id, body));
            }
        }
        let find = |item| signature_of(&signatures, item);
        let implementations = implementations(&signatures);
        let context = |index| Context {
            names: names(index),
            signatures: &find,
            implementations: &implementations,
        };
        for (index, item, body) in bodies {
            let context = context(index);
            let signature = find(item).unwrap();
            let problems = asterion_check::check_signature(item, signature, &context);
            self.diagnostics.push(problems);
            if let Some(body) = body {
                let (checked, diagnostics) =
                    asterion_check::check_body(item, signature, &body, &context);
                self.diagnostics.push(diagnostics);
                self.bodies.push(CheckedBody {
                    item,
                    body,
                    checked,
                });
            }
        }
        let checked = |item| checked_code(&self.bodies, item);
        let items: Vec<_> = signatures.iter().map(|(item, _)| *item).collect();
        let context = context(files.len() - 1);
        let endless = asterion_check::endless_types(&items, &context, &checked);
        let circular = asterion_check::circular_values(&items, &context, &checked);
        self.diagnostics.extend([endless, circular]);
        self.diagnostics.extend(start(&context));
    }

    /// The diagnostics as `main:3 error[TYP-15] 5: this should be ...`, sorted by place.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let diagnostics = self.diagnostics.iter().flat_map(Diagnostics::iter);
        for diagnostic in diagnostics {
            let report = diagnostic.report();
            assert!(
                diagnostic.severity() != Severity::InternalError,
                "{}",
                report.message()
            );
            let (file, range) = self.position(report.location());
            let source = &self.sources[file];
            let start = source.line_column(range.start());
            let code = source.text().get(Range::<usize>::from(range));
            let mut text = format!(
                "{}[{}] `{}`: {}",
                diagnostic.severity(),
                report.rule().unwrap(),
                code.unwrap().lines().next().unwrap_or_default(),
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
                write!(text, " [line {line}: {}]", label.message).unwrap();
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

/// The problems with the function that the program starts with.
fn start(context: &Context<'_>) -> Option<Diagnostics> {
    let main = asterion_check::main_function(context)?;
    let signature = (context.signatures)(main)?;
    let (_, problems) = asterion_check::check_main(main, signature, context);
    Some(problems)
}

fn implementations(signatures: &[(ItemId, Signature)]) -> Implementations {
    let signatures = signatures.iter();
    Implementations::new(signatures.map(|(item, signature)| (*item, signature)))
}

fn signature_of(signatures: &[(ItemId, Signature)], item: ItemId) -> Option<&Signature> {
    let (_, signature) = signatures.iter().find(|(other, _)| *other == item)?;
    Some(signature)
}

fn checked_code(bodies: &[CheckedBody], item: ItemId) -> Option<&Checked> {
    let found = bodies.iter().find(|body| body.item == item)?;
    Some(&found.checked)
}

/// What each file declares and imports, and the problems with that.
fn module_scopes(files: &[File], program: &Program<'_>) -> (Vec<ModuleScope>, Vec<Diagnostics>) {
    let scopes = files
        .iter()
        .map(|file| asterion_resolve::module_scope(file.id, program));
    scopes.unzip()
}
