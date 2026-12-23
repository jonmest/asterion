//! Checks small programs that are written as text.

use std::fmt::Write;
use std::iter;
use std::mem;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use asterion_check::{Checked, Context, Implementations};
use asterion_diag::{Diagnostics, ErrorReported, Location, Severity};
use asterion_resolve::{
    Body, Declaration, EffectNames, ItemTree, ModuleScope, Modules, Names, Program, Signature,
    SourceMap,
};
use asterion_span::{FileId, ItemId, SourceFiles, SymbolTable, TextRange, UnorderedMap};
use asterion_syntax::ast::{AstNode, SourceFile};

pub(crate) const PRELUDE: &str = include_str!("../../../../../stdlib/src/prelude.ast");
const LIBRARY: [(&str, &str); 42] = [
    (
        "std/option",
        include_str!("../../../../../stdlib/src/option.ast"),
    ),
    (
        "std/result",
        include_str!("../../../../../stdlib/src/result.ast"),
    ),
    (
        "std/array",
        include_str!("../../../../../stdlib/src/array.ast"),
    ),
    (
        "std/range",
        include_str!("../../../../../stdlib/src/range.ast"),
    ),
    (
        "std/list",
        include_str!("../../../../../stdlib/src/list.ast"),
    ),
    (
        "std/core/stream",
        include_str!("../../../../../stdlib/src/core/stream/lib.ast"),
    ),
    (
        "std/core/stream/stream",
        include_str!("../../../../../stdlib/src/core/stream/stream.ast"),
    ),
    (
        "std/core/stream/text_lines",
        include_str!("../../../../../stdlib/src/core/stream/text_lines.ast"),
    ),
    (
        "std/core/stream/writer",
        include_str!("../../../../../stdlib/src/core/stream/writer.ast"),
    ),
    ("std/map", include_str!("../../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../../stdlib/src/set.ast")),
    (
        "std/debug",
        include_str!("../../../../../stdlib/src/debug.ast"),
    ),
    (
        "std/console",
        include_str!("../../../../../stdlib/src/console.ast"),
    ),
    (
        "std/html",
        include_str!("../../../../../stdlib/src/html.ast"),
    ),
    (
        "std/date",
        include_str!("../../../../../stdlib/src/date.ast"),
    ),
    (
        "std/time_of_day",
        include_str!("../../../../../stdlib/src/time_of_day.ast"),
    ),
    (
        "std/date_time",
        include_str!("../../../../../stdlib/src/date_time.ast"),
    ),
    (
        "std/uuid",
        include_str!("../../../../../stdlib/src/uuid.ast"),
    ),
    (
        "std/http",
        include_str!("../../../../../stdlib/src/http.ast"),
    ),
    (
        "std/http/fields",
        include_str!("../../../../../stdlib/src/http/fields.ast"),
    ),
    (
        "std/http/form",
        include_str!("../../../../../stdlib/src/http/form.ast"),
    ),
    (
        "std/json",
        include_str!("../../../../../stdlib/src/json.ast"),
    ),
    (
        "std/decimal",
        include_str!("../../../../../stdlib/src/decimal.ast"),
    ),
    (
        "std/random",
        include_str!("../../../../../stdlib/src/random.ast"),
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
    ("std/f32", include_str!("../../../../../stdlib/src/f32.ast")),
    ("std/f64", include_str!("../../../../../stdlib/src/f64.ast")),
    ("std/u8", include_str!("../../../../../stdlib/src/u8.ast")),
    ("std/u16", include_str!("../../../../../stdlib/src/u16.ast")),
    ("std/u32", include_str!("../../../../../stdlib/src/u32.ast")),
    ("std/u64", include_str!("../../../../../stdlib/src/u64.ast")),
    (
        "std/usize",
        include_str!("../../../../../stdlib/src/usize.ast"),
    ),
    (
        "std/clock",
        include_str!("../../../../../stdlib/src/clock.ast"),
    ),
    (
        "std/duration",
        include_str!("../../../../../stdlib/src/duration.ast"),
    ),
    (
        "std/async",
        include_str!("../../../../../stdlib/src/async.ast"),
    ),
    (
        "std/testing",
        include_str!("../../../../../stdlib/src/testing.ast"),
    ),
    (
        "std/char",
        include_str!("../../../../../stdlib/src/char.ast"),
    ),
];

struct File {
    id: FileId,
    map: Arc<SourceMap>,
    tree: Arc<ItemTree>,
    declarations: Vec<Declaration>,
    syntax_error: Option<ErrorReported>,
}

/// The code of a declaration, and what the checker found out about it.
#[derive(Clone)]
pub(crate) struct CheckedBody {
    /// The declaration.
    pub(crate) item: ItemId,
    /// The code that was resolved.
    pub(crate) body: Arc<Body>,
    /// What the checker found out about the code.
    pub(crate) checked: Arc<Checked>,
}

/// A file of the standard library, without the syntax nodes of its declarations.
struct LibraryFile {
    /// The file.
    id: FileId,
    /// Where each node is in the text.
    map: Arc<SourceMap>,
    /// What the file declares and imports.
    tree: Arc<ItemTree>,
}

impl From<File> for LibraryFile {
    fn from(file: File) -> Self {
        Self {
            id: file.id,
            map: file.map,
            tree: file.tree,
        }
    }
}

/// The standard library, read, resolved, and checked once for every test.
struct Library {
    /// The names of the standard library and the programs that use it.
    symbols: SymbolTable,
    /// The modules of the standard library.
    modules: Modules,
    /// The files of the standard library.
    files: Vec<LibraryFile>,
    /// The names that each file of the standard library declares and imports.
    scopes: Vec<ModuleScope>,
    /// The signatures of the declarations of the standard library.
    signatures: Vec<(ItemId, Signature)>,
    /// The checked bodies of the standard library.
    bodies: Vec<CheckedBody>,
    /// What went wrong in the standard library.
    problems: Vec<Diagnostics>,
}

/// The standard library, built the first time a test needs it.
static STDLIB: LazyLock<Library> = LazyLock::new(Library::new);

impl Library {
    /// Reads, resolves, and checks the standard library.
    fn new() -> Self {
        let mut builder = LibraryBuilder::default();
        let mut modules = builder.read_library();
        let files = &builder.files;
        let find = |id| tree_of(files, id);
        modules.pass_on(&find, &builder.symbols);
        let program = Program {
            symbols: &builder.symbols,
            modules: &modules,
            trees: &find,
            mentions: &|_, _| true,
        };
        let (scopes, scope_problems) = module_scopes(files, &program);
        let scope_refs: Vec<_> = scopes.iter().collect();
        let mut resolved = Resolved {
            signatures: Vec::new(),
            bodies: Vec::new(),
            diagnostics: mem::take(&mut builder.diagnostics),
        };
        resolved.diagnostics.extend(scope_problems);
        for (index, file) in files.iter().enumerate() {
            resolved.add_file(index, file, program, &scope_refs);
        }
        let Resolved {
            signatures,
            bodies,
            mut diagnostics,
        } = resolved;
        let combined: Vec<_> = signatures
            .iter()
            .map(|(item, signature)| (*item, signature))
            .collect();
        let positions = positions_of(combined.iter().map(|(item, _)| *item));
        let find = |item| signature_in(&combined, &positions, item);
        let implementations = implementations(&combined);
        let context = |index: usize| Context {
            names: Names {
                program,
                own: scope_refs[index],
                prelude: (index != 0).then(|| scope_refs[0]),
            },
            signatures: &find,
            implementations: &implementations,
        };
        let bodies = check_all(&context, bodies, &mut diagnostics);
        let files = builder.files.into_iter().map(LibraryFile::from).collect();
        Self {
            symbols: builder.symbols,
            modules,
            files,
            scopes,
            signatures,
            bodies,
            problems: diagnostics,
        }
    }
}

/// Builds the standard library before it is checked.
#[derive(Default)]
struct LibraryBuilder {
    /// The names of the standard library.
    symbols: SymbolTable,
    /// The source files of the standard library.
    sources: SourceFiles,
    /// The parsed files of the standard library.
    files: Vec<File>,
    /// Problems found while reading the files.
    diagnostics: Vec<Diagnostics>,
}

impl LibraryBuilder {
    /// Reads the standard library and returns its modules.
    fn read_library(&mut self) -> Modules {
        let prelude = self.add_file("prelude", PRELUDE);
        let mut modules = Modules::default();
        modules.add_to_library(prelude);
        for (path, text) in LIBRARY {
            let id = self.add_file(path, text);
            modules.insert(path, id);
            modules.add_to_library(id);
        }
        modules
    }

    /// Reads one file of the standard library.
    fn add_file(&mut self, path: &str, text: &str) -> FileId {
        let id = self.sources.add(path, text);
        let (file, diagnostics) = parse_file(id, text, &self.symbols);
        self.files.push(file);
        self.diagnostics.push(diagnostics);
        id
    }
}

/// A program and everything that was found out about it.
pub(crate) struct Project {
    pub(crate) symbols: &'static SymbolTable,
    sources: SourceFiles,
    files: Vec<File>,
    diagnostics: Vec<Diagnostics>,
    pub(crate) bodies: Vec<CheckedBody>,
}

impl Project {
    /// Files start with a line such as `//! file: domain/order`. Text without one is `main`.
    pub(crate) fn new(text: &str) -> Self {
        let library = &*STDLIB;
        let mut sources = SourceFiles::default();
        for (path, content) in iter::once(("prelude", PRELUDE)).chain(LIBRARY) {
            sources.add(path, content);
        }
        let files = library.files.iter().map(|file| File {
            id: file.id,
            map: Arc::clone(&file.map),
            tree: Arc::clone(&file.tree),
            declarations: Vec::new(),
            syntax_error: None,
        });
        let mut project = Self {
            symbols: &library.symbols,
            sources,
            files: files.collect(),
            diagnostics: library.problems.clone(),
            bodies: library.bodies.clone(),
        };
        let mut modules = library.modules.clone();
        let text = if text.starts_with("//! file: ") {
            text.to_owned()
        } else {
            format!("//! file: main\n{text}")
        };
        for file in text.split("//! file: ").skip(1) {
            let (path, text) = file.split_once('\n').unwrap();
            project.add_module(path, text, &mut modules);
        }
        modules.pass_on(&|id| tree_of(&project.files, id), project.symbols);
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
        let (file, diagnostics) = parse_file(id, text, self.symbols);
        self.diagnostics.push(diagnostics);
        self.files.push(file);
        id
    }

    fn check(&mut self, modules: &Modules) {
        let library = &*STDLIB;
        let library_len = library.files.len();
        let files = &self.files;
        let find = |id| tree_of(files, id);
        let program = Program {
            symbols: self.symbols,
            modules,
            trees: &find,
            mentions: &|_, _| true,
        };
        let (main_scopes, scope_problems) = module_scopes(&files[library_len..], &program);
        self.diagnostics.extend(scope_problems);
        let mut scopes: Vec<&ModuleScope> = library.scopes.iter().collect();
        scopes.extend(main_scopes.iter());
        let mut resolved = Resolved::default();
        for (offset, file) in files[library_len..].iter().enumerate() {
            resolved.add_file(library_len + offset, file, program, &scopes);
        }
        resolved.replace_effect_names();
        let Resolved {
            signatures,
            bodies,
            diagnostics,
        } = resolved;
        self.diagnostics.extend(diagnostics);
        let combined: Vec<(ItemId, &Signature)> = library
            .signatures
            .iter()
            .chain(signatures.iter())
            .map(|(item, signature)| (*item, signature))
            .collect();
        let positions = positions_of(combined.iter().map(|(item, _)| *item));
        let find = |item| signature_in(&combined, &positions, item);
        let implementations = implementations(&combined);
        let context = |index: usize| Context {
            names: Names {
                program,
                own: scopes[index],
                prelude: (index != 0).then(|| scopes[0]),
            },
            signatures: &find,
            implementations: &implementations,
        };
        let checked = check_all(&context, bodies, &mut self.diagnostics);
        self.bodies.extend(checked);
        let body_positions = positions_of(self.bodies.iter().map(|body| body.item));
        let checked_code = |item| checked_code(&self.bodies, &body_positions, item);
        let items: Vec<_> = combined.iter().map(|(item, _)| *item).collect();
        let context = context(files.len() - 1);
        let endless = asterion_check::endless_types(&items, &context, &checked_code);
        let circular = asterion_check::circular_values(&items, &context, &checked_code);
        self.diagnostics.extend([endless, circular]);
        self.diagnostics.extend(start(&context, &self.bodies));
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
            if let Some(difference) = report.compared() {
                let name = (difference.expected_name.as_ref())
                    .map_or_else(String::new, |name| format!(" (`{name}`)"));
                let (expected, actual) = (&difference.expected, &difference.actual);
                write!(text, " {{expected{name} `{expected}`, actual `{actual}`}}").unwrap();
            }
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

/// Reads one file of text.
fn parse_file(id: FileId, text: &str, symbols: &SymbolTable) -> (File, Diagnostics) {
    let parsed = asterion_syntax::parse(text);
    let mut diagnostics = Diagnostics::default();
    let mut syntax_error = None;
    for error in parsed.errors() {
        syntax_error = Some(diagnostics.error(error.report(id)));
    }
    let source = SourceFile::cast(parsed.syntax()).unwrap();
    let file = File {
        id,
        map: Arc::new(SourceMap::new(&source, id, symbols)),
        tree: Arc::new(asterion_resolve::item_tree(&source, id, symbols)),
        declarations: asterion_resolve::declarations(&source, id, symbols),
        syntax_error,
    };
    (file, diagnostics)
}

/// Finds the item tree of the file with `id`.
fn tree_of(files: &[File], id: FileId) -> &ItemTree {
    let found = files.iter().find(|file| file.id == id).unwrap();
    found.tree.as_ref()
}

/// A body after resolution, before it is checked.
struct ResolvedBody {
    /// The index of its file among all files.
    file: usize,
    /// The declaration.
    item: ItemId,
    /// Its code, if it has any.
    body: Option<Body>,
}

/// What resolving the declarations of some files found out.
#[derive(Default)]
struct Resolved {
    /// The resolved signatures.
    signatures: Vec<(ItemId, Signature)>,
    /// The resolved bodies, with declarations that have no code.
    bodies: Vec<ResolvedBody>,
    /// What went wrong while resolving.
    diagnostics: Vec<Diagnostics>,
}

impl Resolved {
    /// Replaces each name for several effects by its effects (EFF-37). The standard library has
    /// no such names.
    fn replace_effect_names(&mut self) {
        let all = self.signatures.iter();
        let names = EffectNames::new(all.map(|(item, signature)| (*item, signature)));
        for (_, signature) in &mut self.signatures {
            names.expand(signature);
        }
        for resolved in &mut self.bodies {
            if let Some(body) = &mut resolved.body {
                names.expand_body(body);
            }
        }
    }

    /// Resolves the declarations of the file at `index`.
    fn add_file<'program>(
        &mut self,
        index: usize,
        file: &File,
        program: Program<'program>,
        scopes: &[&'program ModuleScope],
    ) {
        let names = Names {
            program,
            own: scopes[index],
            prelude: (index != 0).then(|| scopes[0]),
        };
        for declaration in &file.declarations {
            let (signature, problems) =
                asterion_resolve::signature(declaration, &names, file.syntax_error);
            let (body, more) = asterion_resolve::body(declaration, &names, file.syntax_error);
            self.diagnostics.extend([problems, more]);
            self.signatures.push((declaration.id, signature));
            self.bodies.push(ResolvedBody {
                file: index,
                item: declaration.id,
                body,
            });
        }
    }
}

/// Checks the resolved declarations and returns their checked bodies.
fn check_all<'context>(
    context: &impl Fn(usize) -> Context<'context>,
    resolved: Vec<ResolvedBody>,
    diagnostics: &mut Vec<Diagnostics>,
) -> Vec<CheckedBody> {
    let mut bodies = Vec::new();
    for resolved in resolved {
        let context = context(resolved.file);
        let signature = (context.signatures)(resolved.item).unwrap();
        let problems = asterion_check::check_signature(resolved.item, signature, &context);
        diagnostics.push(problems);
        if let Some(body) = resolved.body {
            let (checked, problems) =
                asterion_check::check_body(resolved.item, signature, &body, &context);
            diagnostics.push(problems);
            bodies.push(CheckedBody {
                item: resolved.item,
                body: Arc::new(body),
                checked: Arc::new(checked),
            });
        }
    }
    bodies
}

/// The problems with the function that the program starts with.
fn start(context: &Context<'_>, bodies: &[CheckedBody]) -> Option<Diagnostics> {
    let main = asterion_check::main_function(context)?;
    let signature = (context.signatures)(main)?;
    let code = bodies.iter().find(|body| body.item == main);
    let checked = code.map(|code| &*code.checked);
    let (_, problems) = asterion_check::check_main(main, signature, checked, context);
    Some(problems)
}

fn implementations(signatures: &[(ItemId, &Signature)]) -> Implementations {
    let signatures = signatures.iter();
    Implementations::new(signatures.map(|(item, signature)| (*item, *signature)))
}

/// Where each item is in a list, so that finding one does not read the whole list.
fn positions_of(items: impl Iterator<Item = ItemId>) -> UnorderedMap<ItemId, usize> {
    let mut positions = UnorderedMap::default();
    for (position, item) in items.enumerate() {
        if positions.get(&item).is_none() {
            positions.insert(item, position);
        }
    }
    positions
}

fn signature_in<'signature>(
    signatures: &[(ItemId, &'signature Signature)],
    positions: &UnorderedMap<ItemId, usize>,
    item: ItemId,
) -> Option<&'signature Signature> {
    let (_, signature) = signatures.get(*positions.get(&item)?)?;
    Some(*signature)
}

fn checked_code<'bodies>(
    bodies: &'bodies [CheckedBody],
    positions: &UnorderedMap<ItemId, usize>,
    item: ItemId,
) -> Option<&'bodies Checked> {
    let found = bodies.get(*positions.get(&item)?)?;
    Some(found.checked.as_ref())
}

/// What each file declares and imports, and the problems with that.
fn module_scopes(files: &[File], program: &Program<'_>) -> (Vec<ModuleScope>, Vec<Diagnostics>) {
    let scopes = files
        .iter()
        .map(|file| asterion_resolve::module_scope(file.id, program));
    scopes.unzip()
}
