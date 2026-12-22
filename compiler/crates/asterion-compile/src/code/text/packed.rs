//! Files that a program carries inside itself (PRG-54). `packed.text("schema.sql")` stays a call of
//! the function of `std/packed`, and gets the content of the file as its argument.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Expr, ExprId, Literal, PackageId};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;

use crate::code::lowering::Code;

/// Reads a file for `std/packed`: the position of the package that names it, and its path from the
/// folder of the modules of that package.
pub type ReadPacked<'files> = dyn Fn(usize, &str) -> Result<Vec<u8>, PackedError> + 'files;

/// Why a file cannot be put into a program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackedError {
    /// The program was compiled without its files.
    NoFiles,
    /// The path is not one inside the folder of the modules.
    Outside,
    /// A link leads out of the folder of the modules.
    LinkOutside,
    /// The file is not UTF-8, and its text is asked for.
    NotText,
    /// The system cannot read this file, for this reason.
    Unreadable {
        /// The file.
        file: String,
        /// The message of the system.
        message: String,
    },
}

impl PackedError {
    /// The message for the place that names `path`.
    fn message(&self, path: &str) -> String {
        match self {
            Self::NoFiles => format!("`{path}` cannot be read here"),
            Self::Outside => format!(
                "`{path}` is not a path inside the folder of the modules of this package, such as \
                 `schema.sql` or `pages/index.html`"
            ),
            Self::LinkOutside => {
                format!("`{path}` is a link that leads out of the folder of the modules")
            }
            Self::NotText => {
                format!("`{path}` is not UTF-8 text: `packed.bytes` reads any file")
            }
            Self::Unreadable { file, message } => format!("{file}: {message}"),
        }
    }
}

/// The module with the functions for these files.
const MODULE: &str = "std/packed";

/// What a file is read as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Text,
    Bytes,
}

/// The text that each path in the code is replaced by.
pub(crate) type Contents = UnorderedMap<ExprId, String>;

/// Reads the files that the code names. Reports files that cannot be read, and uses of the
/// functions that do not name one.
pub(crate) fn contents(code: &Code<'_, '_>, diagnostics: &mut Diagnostics) -> Contents {
    let mut contents = Contents::default();
    if !code
        .checked
        .uses
        .iter()
        .any(|used| form(code, used.item).is_some())
    {
        return contents;
    }
    let mut report = |node: NodeId, message: String| {
        let place = Location::node(code.item, node);
        diagnostics.error(Report::new(SpecRule::PRG_54, place, message));
    };
    let mut called = Vec::new();
    for (_, expr) in code.body.expressions.iter() {
        let Expr::Call {
            function,
            arguments,
        } = &expr.content
        else {
            continue;
        };
        let Some(form) = form_of(code, *function) else {
            continue;
        };
        called.push(*function);
        let [argument] = &arguments[..] else { continue };
        let path = &code.body.expressions[argument.value];
        let Expr::Literal(Literal::String(text)) = path.content else {
            let message = "the path of a packed file is written out, as in \
                           `packed.text(\"schema.sql\")`, because it is read when the program is \
                           built";
            report(path.node, message.to_owned());
            continue;
        };
        let name = code.project.text(text);
        match content(code, &name, form) {
            Ok(content) => {
                contents.insert(argument.value, content);
            }
            Err(problem) => report(path.node, problem.message(&name)),
        }
    }
    for (id, expr) in code.body.expressions.iter() {
        if form_of(code, id).is_some() && !called.contains(&id) {
            let message = "a function of `std/packed` can only be called with the path of a file";
            report(expr.node, message.to_owned());
        }
    }
    contents
}

/// What the function that an expression names reads, if it is one of `std/packed`.
fn form_of(code: &Code<'_, '_>, function: ExprId) -> Option<Form> {
    form(code, code.checked.functions.get(&function)?.item)
}

fn form(code: &Code<'_, '_>, function: ItemId) -> Option<Form> {
    let file = code.project.file(function.file);
    if file.package != PackageId::LIBRARY || file.module != MODULE {
        return None;
    }
    match &*code.project.text(function.name) {
        "text" => Some(Form::Text),
        "bytes" => Some(Form::Bytes),
        _ => None,
    }
}

/// The content of the file at `path`: its text, or one character for each byte, with the number of
/// the byte.
fn content(code: &Code<'_, '_>, path: &str, form: Form) -> Result<String, PackedError> {
    let package = code.project.file(code.item.file).package;
    let mut packages = code.project.packages.iter();
    let package = packages.position(|link| link.package == package);
    let bytes = (code.project.packed)(package.unwrap_or_default(), path)?;
    match form {
        Form::Text => String::from_utf8(bytes).map_err(|_| PackedError::NotText),
        Form::Bytes => Ok(bytes.into_iter().map(char::from).collect()),
    }
}
