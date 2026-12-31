//! Files that a program carries inside itself (PRG-54). `embed.text("schema.sql")` stays a call of
//! the function of `std/system/embed`, and gets the content of the file as its argument.

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{Expr, ExprId, Literal};
use asterion_span::{ItemId, NodeId, UnorderedMap};
use asterion_spec::SpecRule;
use asterion_spec::library::{names, paths};

use crate::code::lowering::Code;

/// Reads a file for `std/system/embed`: the position of the package that names it, and its path from
/// the folder of the modules of that package. A path with a `/` at its end is a folder: its files come
/// one after the other, each as its path, a zero, the number of its bytes, a zero, and its bytes.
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
                format!(
                    "`{path}` is a link to a file outside of the folder of the modules, or \
                     contains such a link: copy the file into the folder"
                )
            }
            Self::NotText => {
                format!("`{path}` is not UTF-8 text: `embed.bytes` reads any file")
            }
            Self::Unreadable { file, message } => format!("{file}: {message}"),
        }
    }
}

/// What a file is read as.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    Text,
    Bytes,
    Folder,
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
            let message = "write the path of the file as a text in quotes, as in \
                           `embed.text(\"schema.sql\")`, because the file is read when the program \
                           is built";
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
            let message = format!(
                "a function of `{}` can only be called directly, with the path of a file in quotes",
                paths::EMBED
            );
            report(expr.node, message);
        }
    }
    contents
}

/// What the function that an expression names reads, if it is one of `std/system/embed`.
fn form_of(code: &Code<'_, '_>, function: ExprId) -> Option<Form> {
    form(code, code.checked.functions.get(&function)?.item)
}

fn form(code: &Code<'_, '_>, function: ItemId) -> Option<Form> {
    let program = code.context.names.program;
    if program.is(function, names::EMBED_TEXT) {
        Some(Form::Text)
    } else if program.is(function, names::EMBED_BYTES) {
        Some(Form::Bytes)
    } else if program.is(function, names::EMBED_FOLDER) {
        Some(Form::Folder)
    } else {
        None
    }
}

/// The content of the file at `path`: its text, or one character for each byte, with the number of
/// the byte.
fn content(code: &Code<'_, '_>, path: &str, form: Form) -> Result<String, PackedError> {
    let package = code.project.file(code.item.file).package;
    let mut packages = code.project.packages.iter();
    let package = packages.position(|link| link.package == package);
    let path = match form {
        Form::Text | Form::Bytes => path.to_owned(),
        Form::Folder => format!("{path}/"),
    };
    let bytes = (code.project.packed)(package.unwrap_or_default(), &path)?;
    match form {
        Form::Text => String::from_utf8(bytes).map_err(|_| PackedError::NotText),
        Form::Bytes | Form::Folder => Ok(bytes.into_iter().map(char::from).collect()),
    }
}
