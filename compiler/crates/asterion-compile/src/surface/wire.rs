//! What of an API reaches the other program, as text that a person reads in a diff (PRG-25).

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};

/// The APIs of a package: its effects with `deriving (Remote)`, by their names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apis {
    pub(crate) apis: BTreeMap<String, Api>,
}

/// One API.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Api {
    /// Where the service answers, and the version, if they could be read.
    pub(crate) place: Option<Place>,
    /// Why they could not be read. Not part of the text.
    pub(crate) unread: Option<Unread>,
    /// The operations, by their names on the way.
    pub(crate) calls: BTreeMap<String, Call>,
    /// The types that the operations reach, by their names.
    pub(crate) types: BTreeMap<String, Declared>,
}

/// The path and the version of `api` (PRG-20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) path: String,
    pub(crate) version: String,
}

/// Why the path and the version of an API cannot be read (PRG-25).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unread {
    /// The module of the effect has no function `api`.
    NoFunction,
    /// The body of `api` is not `Api { path: "...", version: "..." }`.
    OtherShape,
}

impl Display for Unread {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoFunction => "its module has no function `api`",
            Self::OtherShape => {
                "the body of `api` is not only `Api { path: \"...\", version: \"...\" }`"
            }
        })
    }
}

/// An operation as a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// Whether it only reads, so that a caller sends it with `GET` (PRG-21).
    pub(crate) only_reads: bool,
    pub(crate) parameters: Vec<Field>,
    pub(crate) answer: Answer,
    /// The result, or the type of each value of a stream.
    pub(crate) result: Ty,
    pub(crate) failure: Option<Ty>,
}

/// How the service answers a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Answer {
    /// With one value (PRG-20).
    One,
    /// With values over time (PRG-24).
    Stream,
}

impl Answer {
    /// How messages call it.
    pub(crate) fn kind(self) -> &'static str {
        match self {
            Self::One => "one value",
            Self::Stream => "a stream",
        }
    }
}

/// A type as it is written in the description.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Ty {
    /// A type by its name, with its type arguments.
    Named { name: String, arguments: Vec<Ty> },
    /// A type parameter of the declaration, by its position.
    Param(usize),
    /// `(A, B)`
    Tuple(Vec<Ty>),
}

/// A field of a record or a variant, or a parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) ty: Ty,
    /// Whether decoding reads it as `null` when it is missing (TYP-39).
    pub(crate) may_be_missing: bool,
}

/// A type of the package or of another package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declared {
    /// The number of its type parameters.
    pub(crate) generics: usize,
    pub(crate) shape: Shape,
}

/// What a type is made of on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
    /// An object with fields.
    Record(Record),
    /// One of several variants.
    Sum(Sum),
    /// An alias, or what an `opaque` type wraps.
    Alias(Ty),
    /// An `opaque` type with the function that checks its values (MOD-21).
    Checked(Box<Checked>),
    /// `Encode` or `Decode` is written by hand, with the hash of that code.
    ByHand(String),
}

/// A record on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Record {
    /// Whether it takes no notice of other fields (TYP-103).
    pub(crate) ignores_unknown: bool,
    /// The fields, sorted by their names.
    pub(crate) fields: Vec<Field>,
}

/// A sum type on the way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sum {
    /// Whether it takes no notice of other fields (TYP-103).
    pub(crate) ignores_unknown: bool,
    /// The field with the name of the variant. Without one, a value is a text (TYP-102).
    pub(crate) tag: Option<String>,
    /// The variants, sorted by their names, and then the one for all other names.
    pub(crate) variants: Vec<Variant>,
}

/// An `opaque` type and the function that checks it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Checked {
    pub(crate) inner: Shape,
    pub(crate) function: String,
    pub(crate) hash: String,
}

/// A variant of a sum type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Variant {
    /// Its name, or nothing for the one that takes all other names.
    pub(crate) name: String,
    pub(crate) payload: Payload,
}

/// What a variant contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Payload {
    Nothing,
    Labeled(Vec<Field>),
    /// It takes every name that the others do not have, and holds at most that name (TYP-80).
    OtherNames,
}

impl Apis {
    /// Whether the package has no API.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.apis.is_empty()
    }

    /// The APIs whose path and version cannot be read, each with its name and why.
    #[must_use]
    pub fn unread(&self) -> Vec<String> {
        let apis = self.apis.iter();
        let unread = apis.filter_map(|(name, api)| Some((name, api.unread?)));
        let unread = unread.map(|(name, why)| {
            format!("the path and the version of `{name}` cannot be read: {why}")
        });
        unread.collect()
    }
}

impl Ty {
    /// A type of the standard library, or one of the package that has no type arguments.
    pub(crate) fn named(name: impl Into<String>, arguments: Vec<Self>) -> Self {
        Self::Named {
            name: name.into(),
            arguments,
        }
    }
}

impl Shape {
    /// Whether it is such a type that takes all other names as well (TYP-80).
    pub(crate) fn reads_every_text(&self) -> bool {
        let Self::Sum(sum) = self else {
            return false;
        };
        let mut payloads = sum.variants.iter().map(|variant| &variant.payload);
        self.is_text() && payloads.any(|payload| *payload == Payload::OtherNames)
    }

    /// Whether it is a sum type whose JSON is a text, the name of a variant (TYP-26).
    pub(crate) fn is_text(&self) -> bool {
        matches!(self, Self::Sum(Sum { tag: None, .. }))
    }
}

impl Display for Apis {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for (index, (name, api)) in self.apis.iter().enumerate() {
            if index > 0 {
                writeln!(f)?;
            }
            for line in api.lines(name) {
                writeln!(f, "{line}")?;
            }
        }
        Ok(())
    }
}

impl Api {
    /// The lines of the description of the API `name`: the line `api`, and the indented lines of
    /// its calls and types.
    pub(crate) fn lines(&self, name: &str) -> Vec<String> {
        let place = self
            .place
            .as_ref()
            .map_or("? version ?".to_owned(), |place| {
                format!("{} version {}", quoted(&place.path), quoted(&place.version))
            });
        let mut lines = vec![format!("api {name} at {place}")];
        for (name, call) in &self.calls {
            let word = if call.only_reads { "read" } else { "call" };
            lines.push(format!("  {word} {name}{call}"));
        }
        for (name, declared) in &self.types {
            let generics = vec!["_"; declared.generics];
            let generics = if generics.is_empty() {
                String::new()
            } else {
                format!("[{}]", generics.join(", "))
            };
            lines.push(format!("  type {name}{generics} = {}", declared.shape));
        }
        lines
    }
}

impl Display for Call {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "({}) -> ", list(&self.parameters))?;
        if self.answer == Answer::Stream {
            f.write_str("stream ")?;
        }
        write!(f, "{}", self.result)?;
        if let Some(failure) = &self.failure {
            write!(f, " fails {failure}")?;
        }
        Ok(())
    }
}

impl Display for Ty {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named { name, arguments } if arguments.is_empty() => f.write_str(name),
            Self::Named { name, arguments } => write!(f, "{name}[{}]", list(arguments)),
            Self::Param(position) => write!(f, "#{position}"),
            Self::Tuple(parts) => write!(f, "({})", list(parts)),
        }
    }
}

impl Display for Field {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mark = if self.may_be_missing { "?" } else { "" };
        write!(f, "{}{mark}: {}", name(&self.name), self.ty)
    }
}

impl Display for Shape {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Record(record) => {
                if record.ignores_unknown {
                    f.write_str(IGNORED)?;
                }
                write!(f, "{}", Fields(&record.fields))
            }
            Self::Sum(sum) => {
                if sum.ignores_unknown {
                    f.write_str(IGNORED)?;
                }
                if let Some(tag) = &sum.tag {
                    write!(f, "tag {} ", quoted(tag))?;
                }
                let variants: Vec<_> = sum.variants.iter().map(ToString::to_string).collect();
                write!(f, "| {}", variants.join(" | "))
            }
            Self::Alias(ty) => write!(f, "{ty}"),
            Self::Checked(checked) => write!(
                f,
                "{} checked by {} {}",
                checked.inner, checked.function, checked.hash
            ),
            Self::ByHand(hash) => write!(f, "written by hand {hash}"),
        }
    }
}

impl Display for Variant {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let name = name(&self.name);
        match &self.payload {
            Payload::Nothing => f.write_str(&name),
            Payload::Labeled(fields) => write!(f, "{name} {}", Fields(fields)),

            // A name with this sign is in quotes.
            Payload::OtherNames => f.write_str("*"),
        }
    }
}

/// What stands before a type that takes no notice of names that it does not have.
pub(crate) const IGNORED: &str = "unknown ignored ";

/// Fields in braces.
struct Fields<'fields>(&'fields [Field]);

impl Display for Fields<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            f.write_str("{}")
        } else {
            write!(f, "{{ {} }}", list(self.0))
        }
    }
}

fn list(items: &[impl Display]) -> String {
    let items: Vec<_> = items.iter().map(ToString::to_string).collect();
    items.join(", ")
}

/// Whether a character can be in a name that is written without quotes.
pub(crate) fn is_in_name(character: char) -> bool {
    character.is_alphanumeric() || matches!(character, '_' | '.' | '/' | '@' | '-')
}

/// The name of a field or a variant, in quotes if it is not one word, as a name for the outside can
/// be (TYP-67).
fn name(name: &str) -> String {
    if !name.is_empty() && name.chars().all(is_in_name) {
        name.to_owned()
    } else {
        quoted(name)
    }
}

/// A text in quotes, with `\` before `"` and `\`.
fn quoted(text: &str) -> String {
    let mut written = String::from('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            written.push('\\');
        }
        written.push(character);
    }
    written.push('"');
    written
}
