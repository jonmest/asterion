//! The first line of a message about two types that differ inside: what is wrong at the innermost
//! difference, in words (ARC-22).

use asterion_diag::{Difference, Location, Report};
use asterion_resolve::{SignatureKind, TypeDefinition, TypeRef};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::compared::{self, Comparer, Found, Kind, Step};
use crate::types::display::Writer;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Comparison, Origin, Unifier};
use crate::types::written::Written;

/// Types longer than this are described in the first line instead of written out.
const SHORT: usize = 40;

/// The kind of a type, as in "a function inside `f`".
struct What {
    article: &'static str,
    word: String,
}

impl What {
    fn new(word: &str) -> Self {
        let starts_with_vowel = word
            .trim_start_matches('`')
            .starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']);
        Self {
            article: if starts_with_vowel { "an" } else { "a" },
            word: word.to_owned(),
        }
    }

    fn named(writer: &Writer<'_, '_, Unifier>, ty: TyId) -> Self {
        match writer.types.get(ty) {
            Ty::Function(_) => Self::new("function"),
            Ty::Tuple(_) => Self::new("group"),
            Ty::Array(_) => Self::new("`Array`"),
            Ty::Named(item, _) => Self::new(&format!("`{}`", writer.name_of(*item))),
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => Self::new("value"),
        }
    }
}

/// Writes the first line.
struct Headline<'writer, 'program, 'types> {
    writer: &'writer Writer<'program, 'types, Unifier>,
    /// What the message is about, such as "`f` of `apply`".
    subject: &'writer str,
}

impl Checker<'_, '_> {
    /// The first line and the two types under each other, if they differ inside and not as a
    /// whole, or if one of them is too long to read on one line with the other.
    pub(crate) fn difference(
        &mut self,
        found: TyId,
        want: Want,
        subject: &str,
        alias: Option<String>,
    ) -> Option<Shown> {
        let changes = self.unifier.changes();
        compared::bind(&mut self.unifier, want.ty, found);
        let writer = self.writer();
        let compared = Comparer::new(&writer).compare(want.ty, found);
        let headline = Headline {
            writer: &writer,
            subject,
        };
        let message = match &compared.found[..] {
            [] => None,
            [
                Found {
                    path,
                    kind: Kind::Types { expected, actual },
                },
            ] if path.is_empty() => {
                let is_long = expected.len().max(actual.len()) > SHORT;
                is_long.then(|| headline.whole(want.ty, found))
            }
            [first, rest @ ..] => Some(headline.sentence(first, want.ty) + &more(rest.len())),
        };
        let difference = Difference::new(compared.part, alias);
        let is_open = difference.expected.contains('_') || difference.actual.contains('_');
        let unknown = if is_open {
            self.undecided(want.ty, found)
        } else {
            None
        };
        self.unifier.undo(changes);
        Some(Shown {
            message: message?,
            difference,
            unknown,
        })
    }

    /// The name of the alias that is written for the type that is wanted, if one without type
    /// arguments is, in the type of a result, a parameter, or an annotation. Types forget their
    /// aliases (TYP-13), but a message names the type as the code writes it.
    pub(crate) fn written_alias(&mut self, want: Want) -> Option<String> {
        let content = match want.because {
            Because::Result(node) | Because::Annotation(node) | Because::Item(node) => {
                let in_body = self.body.types.iter().map(|(_, ty)| ty);
                let mut all = in_body.chain(self.signature.types.iter().map(|(_, ty)| ty));
                &all.find(|ty| ty.node == node)?.content
            }
            Because::Argument {
                callee: Some(callee),
                position,
                ..
            } => {
                let signature = (self.context.signatures)(callee)?;
                let SignatureKind::Function(function) = &signature.kind else {
                    return None;
                };
                let parameter = function.parameters.get(position)?;
                &signature.types[parameter.ty].content
            }
            Because::Argument { .. }
            | Because::ClosureResult(_)
            | Because::Test
            | Because::ClosureParameter
            | Because::Field(_)
            | Because::Condition
            | Because::Logic
            | Because::Branch(_)
            | Because::Left(_)
            | Because::Element(_)
            | Because::Position
            | Because::Rest
            | Because::NoElse
            | Because::Statement
            | Because::Answer(_)
            | Because::Handled
            | Because::Stopped(_)
            | Because::Deferred
            | Because::Loop
            | Because::For
            | Because::Assigned(_) => return None,
        };
        let TypeRef::Named(alias, arguments) = content else {
            return None;
        };
        let (alias, node) = (*alias, self.node(self.body.value));
        let declared = self.context.declared(alias)?;
        if !arguments.is_empty() || !matches!(declared.definition, TypeDefinition::Alias(_)) {
            return None;
        }
        let types = &mut self.unifier.types;
        let target = Written::silent(self.context, self.item, types, |written| {
            written.named(alias, Box::new([]), node)
        });
        let is_same = self.unifier.compare(target, want.ty) == Comparison::Equal;
        is_same.then(|| self.text(alias.name))
    }

    /// What the parts written as `_` stand for, if they are all type parameters of something
    /// that is used here.
    fn undecided(&self, expected: TyId, actual: TyId) -> Option<String> {
        let mut generics = Vec::new();
        let variables = self.unifier.variables_in(expected);
        for ty in variables
            .into_iter()
            .chain(self.unifier.variables_in(actual))
        {
            let Ty::Variable(variable) = *self.unifier.get(ty) else {
                continue;
            };
            let Origin::Generic { name, of } = self.unifier.variables[variable].origin else {
                return None;
            };
            let generic = format!("`{}` of `{}`", self.text(name), self.text(of));
            if !generics.contains(&generic) {
                generics.push(generic);
            }
        }
        match &generics[..] {
            [] => None,
            [only] => Some(format!(
                "`_` stands for the type parameter {only}, which is not known here"
            )),
            [_, _, ..] => Some(format!(
                "each `_` stands for one of the type parameters {}, which are not known here",
                listed(&generics)
            )),
        }
    }
}

/// The first line of a message, the two types, and what their unknown parts stand for.
pub(crate) struct Shown {
    pub(crate) message: String,
    difference: Difference,
    unknown: Option<String>,
}

impl Shown {
    /// Adds the two types, and what their unknown parts stand for, to the message.
    pub(crate) fn add_to(self, report: Report) -> Report {
        let report = report.difference(self.difference);
        match self.unknown {
            Some(unknown) => report.note(unknown),
            None => report,
        }
    }
}

/// A type in the signature of a function of an implementation that is not the one that the trait
/// needs (TYP-19). If they differ inside and one of them is long, the message says where, and
/// shows both under each other.
pub(crate) fn needed_here(
    writer: &Writer<'_, '_, Unifier>,
    expected: TyId,
    found: TyId,
    place: Location,
) -> Report {
    let compared = Comparer::new(writer).compare(expected, found);
    let difference = Difference::new(compared.part, None);
    let is_long = difference.expected.len().max(difference.actual.len()) > SHORT;
    let headline = Headline {
        writer,
        subject: "it",
    };
    if let [first, rest @ ..] = &compared.found[..]
        && is_long
        && compared.found.iter().all(|found| !found.path.is_empty())
    {
        let sentence = headline.sentence(first, expected) + &more(rest.len());
        let message = format!("the trait needs another type here: {sentence}");
        return Report::new(SpecRule::TYP_19, place, message).difference(difference);
    }
    let (found, expected) = writer.both(found, expected);
    let message = format!("the trait needs `{expected}` here, and not `{found}`");
    Report::new(SpecRule::TYP_19, place, message)
}

/// Two types next to each other.
pub(crate) fn compare(writer: &Writer<'_, '_, Unifier>, expected: TyId, found: TyId) -> Difference {
    Difference::new(Comparer::new(writer).compare(expected, found).part, None)
}

/// The type of a whole function of an implementation, `name`, that is not the one that the trait
/// needs (TYP-19).
pub(crate) fn needed_function(
    writer: &Writer<'_, '_, Unifier>,
    name: &str,
    [expected, found]: [TyId; 2],
    place: Location,
) -> Report {
    let compared = Comparer::new(writer).compare(expected, found);
    let headline = Headline {
        writer,
        subject: name,
    };
    let sentence = match &compared.found[..] {
        [first, rest @ ..] => headline.sentence(first, expected) + &more(rest.len()),
        [] => format!("{name} should have another type"),
    };
    let message = format!("the trait needs another type here: {sentence}");
    let difference = Difference::new(compared.part, None);
    Report::new(SpecRule::TYP_19, place, message).difference(difference)
}

/// How many more parts differ, after the first one.
fn more(count: usize) -> String {
    match count {
        0 => String::new(),
        1 => ", and 1 more part differs".to_owned(),
        _ => format!(", and {count} more parts differ"),
    }
}

impl Headline<'_, '_, '_> {
    /// Two types that differ as a whole: each as text if it is short, and otherwise what it is.
    fn whole(&self, expected: TyId, actual: TyId) -> String {
        let (expected, actual) = (self.short(expected), self.short(actual));
        format!("{} should be {expected}, but is {actual}", self.subject)
    }

    fn short(&self, ty: TyId) -> String {
        let text = self.writer.text(ty);
        if text.len() <= SHORT {
            return format!("`{text}`");
        }
        match self.writer.types.get(ty) {
            Ty::Tuple(values) => format!("a group of {}", count(values.len(), "value")),
            Ty::Function(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_) => {
                let what = What::named(self.writer, ty);
                format!("{} {}", what.article, what.word)
            }
        }
    }

    /// What is wrong at the place of a difference.
    fn sentence(&self, found: &Found, whole: TyId) -> String {
        let path = &found.path[..];
        match &found.kind {
            Kind::Types { expected, actual } => self.types(path, expected, actual, whole),
            Kind::Values { expected, actual } => {
                let values = count(*actual, "value");
                if let [before @ .., Step::Result] = path {
                    let noun = self.noun(before, &What::new("function"), whole);
                    return format!(
                        "{noun} returns a group of {values}, but one of {expected} is needed"
                    );
                }
                let noun = match path {
                    [] => self.subject.to_owned(),
                    [_, ..] => self.noun(path, &What::new("group"), whole),
                };
                format!("{noun} is a group of {values}, but one of {expected} is needed")
            }
            Kind::Parameters { expected, actual } => {
                let noun = self.noun(path, &What::new("function"), whole);
                let actual = count(*actual, "parameter");
                format!("{noun} takes {actual}, but should take {expected}")
            }
            Kind::Effects { extra, missing } => {
                let noun = self.noun(path, &What::new("function"), whole);
                match (&extra[..], &missing[..]) {
                    ([], missing) => format!("{noun} {}, but should be able to", cannot(missing)),
                    (extra, _) => format!("{noun} {}, which is not allowed here", can(extra)),
                }
            }
        }
    }

    /// Two types that differ as a whole, at the end of `path`.
    fn types(&self, path: &[Step], expected: &str, actual: &str, whole: TyId) -> String {
        let Some((last, before)) = path.split_last() else {
            return format!("{} should be `{expected}`, but is `{actual}`", self.subject);
        };
        let held = |name: &str| {
            let what = What::new(&format!("`{name}`"));
            if before.is_empty() && self.subject != "this" {
                let (article, name) = (what.article, what.word);
                return format!(
                    "{} should be {article} {name} of `{expected}`, but is {article} {name} of `{actual}`",
                    self.subject
                );
            }
            let noun = self.noun(before, &what, whole);
            format!("{noun} should hold `{expected}`, but holds `{actual}`")
        };
        match *last {
            Step::Result => {
                let noun = self.noun(before, &What::new("function"), whole);
                format!("{noun} should return `{expected}`, but returns `{actual}`")
            }
            Step::Parameter(at) => {
                let noun = self.noun(before, &What::new("function"), whole);
                let at = nth(at, "parameter");
                format!("{at} of {noun} should be `{expected}`, but is `{actual}`")
            }
            Step::Value(at) => {
                let noun = self.noun(before, &What::new("group"), whole);
                let at = nth(at, "value");
                format!("{at} of {noun} should be `{expected}`, but is `{actual}`")
            }
            Step::Element => held("Array"),
            Step::Argument { of, position } => {
                let name = self.writer.name_of(of);
                let declared = self.writer.context.declared(of);
                let generics = declared.map_or(&[][..], |declared| declared.generics);
                let [_] = generics else {
                    let generic = generics.get(position);
                    let generic = generic.map(|generic| self.writer.context.text(generic.name));
                    let generic = generic.unwrap_or_else(|| "_".to_owned());
                    let noun = self.noun(before, &What::new(&format!("`{name}`")), whole);
                    return format!(
                        "`{generic}` of {noun} should be `{expected}`, but is `{actual}`"
                    );
                };
                held(&name)
            }
        }
    }

    /// The part of the whole type at the end of `path`, which is `what`.
    fn noun(&self, path: &[Step], what: &What, whole: TyId) -> String {
        let subject = if self.subject == "this" {
            format!("this {}", What::named(self.writer, whole).word)
        } else {
            self.subject.to_owned()
        };
        match path {
            [] => subject,
            [Step::Parameter(at)] => format!("{} of {subject}", nth(*at, "parameter")),
            [Step::Value(at)] => format!("{} of {subject}", nth(*at, "value")),
            [Step::Result] => format!("the result of {subject}"),
            [_, ..] => format!("{} {} inside {subject}", what.article, what.word),
        }
    }
}

/// "can use the effect `Files`", or "can fail with `X`".
fn can(effects: &[String]) -> String {
    match effects {
        [only] => match failure(only) {
            Some(error) => format!("can fail with `{error}`"),
            None => format!("can use the effect `{only}`"),
        },
        _ => format!("can use the effects {}", quoted(effects)),
    }
}

fn cannot(effects: &[String]) -> String {
    match effects {
        [only] => match failure(only) {
            Some(error) => format!("cannot fail with `{error}`"),
            None => format!("cannot use the effect `{only}`"),
        },
        _ => format!("cannot use the effects {}", quoted(effects)),
    }
}

/// The type of the error of `Fail[X]`.
fn failure(effect: &str) -> Option<&str> {
    effect.strip_prefix("Fail[")?.strip_suffix(']')
}

/// "`A`, `B` and `C`"
fn quoted(effects: &[String]) -> String {
    let quoted: Vec<_> = effects.iter().map(|effect| format!("`{effect}`")).collect();
    listed(&quoted)
}

/// "A, B and C"
pub(crate) fn listed(texts: &[String]) -> String {
    match texts.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// "1 value", "3 values"
fn count(number: usize, word: &str) -> String {
    if number == 1 {
        format!("1 {word}")
    } else {
        format!("{number} {word}s")
    }
}

/// "the first parameter", for the one at position 0, up to "the twelfth parameter", and then
/// "parameter 13".
fn nth(at: usize, word: &str) -> String {
    const NAMES: [&str; 12] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth",
    ];
    match NAMES.get(at) {
        Some(name) => format!("the {name} {word}"),
        None => format!("{word} {}", at + 1),
    }
}
