//! What the index of a compilation says about each place of the code, for the language server.

use asterion_compile::{Compilation, Library, Origin, OutlineKind, Package, Source};
use asterion_span::{FileId, TextSize};

thread_local! {
    static LIBRARY: Library = Library::new();
}

/// Analyses files that start with a line such as `//! file: domain/order`.
fn analyze(text: &str) -> Compilation {
    let files = text.split("//! file: ").skip(1);
    let sources = files.map(|file| {
        let (module, text) = file.split_once('\n').unwrap();
        Source {
            path: format!("{module}.ast"),
            module: module.to_owned(),
            text: text.to_owned(),
            origin: Origin::Source,
        }
    });
    let package = Package {
        sources: sources.collect(),
        ..Package::default()
    };
    LIBRARY.with(|library| asterion_compile::analyze(library, vec![package]))
}

fn file(compilation: &Compilation, path: &str) -> FileId {
    let mut files = compilation.files.iter();
    files.find(|(_, file)| file.path() == path).unwrap().0
}

/// What is at the first place of `needle` in `path`, moved by `offset` bytes: `name: type`, then
/// `=> header` for the declaration that it refers to, and `@ path:line` for where that is.
fn at(compilation: &Compilation, path: &str, needle: &str, offset: usize) -> String {
    let id = file(compilation, path);
    let text = compilation.files[id].text();
    let position = text.find(needle).unwrap() + offset;
    let spot = compilation
        .index
        .at(id, TextSize::try_from(position).unwrap());
    let Some(spot) = spot else {
        return "nothing".to_owned();
    };
    let mut described = match (&spot.name, &spot.ty) {
        (Some(name), ty) => format!("{name}: {}", ty.as_deref().unwrap_or("-")),
        (None, ty) => ty.as_deref().unwrap_or("-").to_owned(),
    };
    if let Some(referred) = &spot.referred {
        if !referred.header.is_empty() {
            described = format!("{described} => {}", referred.header);
        }
        if !referred.doc.is_empty() {
            described = format!("{described} ({})", referred.doc);
        }
        if let Some(place) = referred.place {
            let file = &compilation.files[place.file];
            let line = file.line_column(place.range.start()).line;
            described = format!("{described} @ {}:{line}", file.path());
        }
    }
    described
}

const PROGRAM: &str = r#"//! file: main
import shapes (Shape, area)

fn main() -> Unit {
  let shapes: Array[Shape] = [Circle(2.0), Square { side: 1.0 }]
  let total = shapes.map(area).sum()
  let first = describe(Square { side: 1.0 })
  let _ = (total, first)
}

fn describe(shape: Shape) -> String {
  match shape {
    Square { side } => "square ${side}"
    Circle(radius) => "circle ${radius}"
  }
}
//! file: shapes
/// A shape on a plane.
pub type Shape =
  | Square { side: f64 }
  | Circle(f64)

/// The area of a shape.
pub fn area(shape: Shape) -> f64 {
  match shape {
    Square { side } => side * side
    Circle(radius) => 3.14 * radius * radius
  }
}
"#;

// [TYP-15], [MOD-01]
#[test]
fn names_have_types_and_declarations() {
    let compilation = analyze(PROGRAM);
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    let at = |needle, offset| at(&compilation, "main.ast", needle, offset);
    assert_eq!(at("let total", 5), "total: f64 @ main.ast:5");
    assert_eq!(
        at("map(area)", 5),
        "fn(Shape) -> f64 => pub fn area(shape: Shape) -> f64 (The area of a shape.) @ shapes.ast:7"
    );
    assert_eq!(at("shapes.map", 2), "shapes: Array[Shape] @ main.ast:4");
    assert_eq!(
        at("Circle(2.0)", 1),
        "fn(f64) -> Shape => Circle(f64) @ shapes.ast:4"
    );
    assert_eq!(at("side }", 0), "side: f64 @ main.ast:12");
    assert_eq!(at("radius)", 0), "radius: f64 @ main.ast:13");
    assert_eq!(at("import shapes", 9), "- => import shapes @ shapes.ast:1");
    assert_eq!(
        at("fn describe", 4),
        "- => fn describe(shape: Shape) -> String @ main.ast:10"
    );
    assert_eq!(
        at("shape: Shape)", 8).split(" @").next().unwrap(),
        "- => pub type Shape =\n  | Square { side: f64 }\n  | Circle(f64) (A shape on a plane.)"
    );
}

// [TYP-15]
#[test]
fn library_functions_have_their_place_in_the_library() {
    let compilation =
        analyze("//! file: main\nfn size(items: Array[i32]) -> usize { items.len() }\n");
    let described = at(&compilation, "main.ast", "len()", 0);
    assert!(described.starts_with("usize => "), "{described}");
    assert!(
        described.ends_with(" @ std/core/array.ast:58"),
        "{described}"
    );
    let library = Library::new();
    let place = compilation
        .index
        .at(file(&compilation, "main.ast"), TextSize::from(44));
    let place = place
        .and_then(|spot| spot.referred.as_ref()?.place)
        .unwrap();
    assert_eq!(library.module_of(place.file), Some("std/core/array"));
    assert_eq!(library.module_of(file(&compilation, "main.ast")), None);
}

// [TYP-15]
#[test]
fn code_with_errors_still_has_types() {
    let compilation =
        analyze("//! file: main\nfn f() -> i32 {\n  let word = \"a\"\n  word + 1\n}\n");
    assert!(!compilation.diagnostics.is_empty());
    assert_eq!(
        at(&compilation, "main.ast", "word =", 0),
        "word: String @ main.ast:2"
    );
}

// [MOD-01]
#[test]
fn the_outline_lists_declarations() {
    let compilation = analyze(PROGRAM);
    let outline = compilation.index.outline(file(&compilation, "shapes.ast"));
    let names: Vec<_> = outline
        .iter()
        .map(|item| {
            let children: Vec<_> = item
                .children
                .iter()
                .map(|child| child.name.as_str())
                .collect();
            format!("{:?} {} [{}]", item.kind, item.name, children.join(", "))
        })
        .collect();
    assert_eq!(names, ["Type Shape [Square, Circle]", "Function area []"]);
    assert_eq!(outline[0].children[0].kind, OutlineKind::Variant);
}

const REMOTE: &str = r#"//! file: shared
import std/encoding (Codec)

pub type Note = { title: String } deriving (Eq, Debug, Codec)

/// What the service can do.
pub effect Notes {
  fn add(note: Note) -> i32
} deriving (Remote)
//! file: main
import shared (Note, Notes, NotesCall)

pub fn sent() -> i32 does Notes {
  Notes.through(fn(call) Notes.serve(call), fn() Notes.add(Note { title: "a" })).unwrap_or(0)
}

pub fn call() -> NotesCall { NotesCall.Add { note: Note { title: "b" } } }
"#;

// [PRG-20], [MOD-01]
#[test]
fn what_deriving_remote_writes_points_at_remote_and_is_not_in_the_outline() {
    let compilation = analyze(REMOTE);
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    let at_main = |needle, offset| at(&compilation, "main.ast", needle, offset);
    let through = at_main("through(", 0);
    assert!(through.starts_with("fn(fn(NotesCall) -> "), "{through}");
    assert!(
        through.contains("=> pub fn through[T, E](") && through.ends_with("@ shared.ast:8"),
        "{through}"
    );
    let serve = at_main("serve(call)", 0);
    assert!(
        serve.contains("=> pub fn serve(call: NotesCall) -> calling.Answer does Notes"),
        "{serve}"
    );
    let ty = at_main("NotesCall {", 0);
    assert!(
        ty.contains("=> pub type NotesCall =\n  | Add { note: Note }"),
        "{ty}"
    );
    assert!(ty.ends_with("@ shared.ast:8"), "{ty}");
    // In the effect, the names are the effect's own, and `Remote` has nothing of its own.
    let at_shared = |needle, offset| at(&compilation, "shared.ast", needle, offset);
    assert_eq!(
        at_shared("Note) -> i32", 0).split(" @").next().unwrap(),
        "- => pub type Note = { title: String } deriving (Eq, Debug, Codec)"
    );
    assert_eq!(at_shared("Remote", 0), "nothing");
    let outline = compilation.index.outline(file(&compilation, "shared.ast"));
    let names: Vec<_> = outline.iter().map(|item| item.name.as_str()).collect();
    assert_eq!(names, ["Note", "Notes"]);
}
