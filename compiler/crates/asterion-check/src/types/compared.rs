//! The parts in which two types differ, for a message that shows them under each other (ARC-22).

use asterion_diag::{Item, List, Part, Side};
use asterion_span::ItemId;

use crate::types::display::Writer;
use crate::types::ty::{Function, Ty, TyId};
use crate::types::unify::{Comparison, Unifier};

/// A step from a type to a part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// The parameter of a function at this position, from 0.
    Parameter(usize),
    /// The result of a function.
    Result,
    /// The value of a group at this position, from 0.
    Value(usize),
    /// The type argument at this position of a named type.
    Argument { of: ItemId, position: usize },
    /// The elements of an `Array`.
    Element,
}

/// What differs at a place in two types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Two types that have nothing in common, or that are too simple to look into.
    Types { expected: String, actual: String },
    /// Groups of different sizes.
    Values { expected: usize, actual: usize },
    /// Functions with different numbers of parameters.
    Parameters { expected: usize, actual: usize },
    /// Effects of a function: those that it has but should not, and those that it should have.
    Effects {
        extra: Vec<String>,
        missing: Vec<String>,
    },
}

/// A difference, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// The steps from the whole type to the part that differs.
    pub(crate) path: Vec<Step>,
    pub(crate) kind: Kind,
}

/// Two types in parts, and their differences in the order of the text.
pub(crate) struct Compared {
    pub(crate) part: Part,
    pub(crate) found: Vec<Found>,
}

/// Lets the unknown types in both types stand for what the other one has wherever that is
/// possible, so that what can be the same is shown the same. The caller undoes it afterwards.
pub(crate) fn bind(unifier: &mut Unifier, expected: TyId, actual: TyId) {
    if unifier.compare(expected, actual) != Comparison::Different {
        // The comparison has just found that this is possible.
        let _possible = unifier.attempt(expected, actual);
        return;
    }
    let pair = (unifier.get(expected).clone(), unifier.get(actual).clone());
    match pair {
        (Ty::Function(expected), Ty::Function(actual)) => {
            bind_all(unifier, &expected.parameters, &actual.parameters);
            bind(unifier, expected.result, actual.result);
        }
        (Ty::Tuple(expected), Ty::Tuple(actual)) => bind_all(unifier, &expected, &actual),
        (Ty::Named(item, expected), Ty::Named(other, actual)) if item == other => {
            bind_all(unifier, &expected, &actual);
        }
        (Ty::Array(expected), Ty::Array(actual)) => bind(unifier, expected, actual),
        (
            Ty::Error(_)
            | Ty::Primitive(_)
            | Ty::Array(_)
            | Ty::Named(..)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Shared(_)
            | Ty::Variable(_),
            _,
        ) => {}
    }
}

fn bind_all(unifier: &mut Unifier, expected: &[TyId], actual: &[TyId]) {
    if expected.len() == actual.len() {
        for (expected, actual) in expected.iter().zip(actual) {
            bind(unifier, *expected, *actual);
        }
    }
}

/// How the items of two lists belong together.
#[derive(Debug, Clone, Copy)]
enum Pairing {
    Both(usize, usize),
    Only(Side, usize),
}

/// Pairs the items of two lists by their position. If one is longer, the items that are the
/// same at the start and at the end of both are paired, and those in between that are left over
/// belong to one side.
fn pairings(expected: &[String], actual: &[String]) -> Vec<Pairing> {
    let shorter = expected.len().min(actual.len());
    let is_same = |(left, right): (&String, &String)| left == right;
    let start = expected
        .iter()
        .zip(actual)
        .take_while(|pair| is_same(*pair));
    let start = start.count();
    let end = expected
        .iter()
        .rev()
        .zip(actual.iter().rev())
        .take(shorter - start);
    let end = end.take_while(|pair| is_same(*pair)).count();
    let middle = shorter - start - end;
    let mut pairings: Vec<_> = (0..start + middle)
        .map(|at| Pairing::Both(at, at))
        .collect();
    let (longer, side) = if expected.len() > actual.len() {
        (expected.len(), Side::Expected)
    } else {
        (actual.len(), Side::Actual)
    };
    let extra = (start + middle)..(longer - end);
    pairings.extend(extra.map(|at| Pairing::Only(side, at)));
    let offset = longer - shorter;
    let ends = (shorter - end)..shorter;
    pairings.extend(ends.map(|at| match side {
        Side::Expected => Pairing::Both(at + offset, at),
        Side::Actual => Pairing::Both(at, at + offset),
    }));
    pairings
}

/// Finds the parts in which two types differ.
pub(crate) struct Comparer<'writer, 'program, 'types> {
    pub(crate) writer: &'writer Writer<'program, 'types, Unifier>,
    found: Vec<Found>,
    path: Vec<Step>,
}

impl<'writer, 'program, 'types> Comparer<'writer, 'program, 'types> {
    pub(crate) fn new(writer: &'writer Writer<'program, 'types, Unifier>) -> Self {
        Self {
            writer,
            found: Vec::new(),
            path: Vec::new(),
        }
    }

    /// Both types in parts.
    pub(crate) fn compare(mut self, expected: TyId, actual: TyId) -> Compared {
        let part = self.part(expected, actual);
        Compared {
            part,
            found: self.found,
        }
    }

    fn part(&mut self, expected: TyId, actual: TyId) -> Part {
        let (expected_text, actual_text) = (self.writer.text(expected), self.writer.text(actual));
        if expected_text == actual_text {
            return self.leaf(expected, actual);
        }
        let types = self.writer.types;
        match (types.get(expected), types.get(actual)) {
            (Ty::Function(expected), Ty::Function(actual)) => self.function(expected, actual),
            (Ty::Tuple(expected), Ty::Tuple(actual)) => {
                Part::List(self.list(Of::Group, expected, actual))
            }
            (Ty::Named(item, expected), Ty::Named(other, actual))
                if item == other && !expected.is_empty() =>
            {
                Part::List(self.list(Of::Named(*item), expected, actual))
            }
            (Ty::Array(expected), Ty::Array(actual)) => {
                self.path.push(Step::Element);
                let part = self.part(*expected, *actual);
                self.path.pop();
                let items = vec![Item { only: None, part }];
                let (open, close) = ("Array[".to_owned(), "]".to_owned());
                Part::List(List { open, items, close })
            }
            (
                Ty::Error(_)
                | Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Associated(_)
                | Ty::Tuple(_)
                | Ty::Function(_)
                | Ty::Row(_)
                | Ty::Effect(..)
                | Ty::Shared(_)
                | Ty::Variable(_),
                _,
            ) => self.leaf(expected, actual),
        }
    }

    /// Two types that are not looked into: the same, or different as a whole.
    fn leaf(&mut self, expected: TyId, actual: TyId) -> Part {
        let (expected_text, actual_text) = self.writer.both(expected, actual);
        if expected_text == actual_text {
            return Part::Same(self.writer.text(expected));
        }
        self.changed(expected_text, actual_text)
    }

    fn changed(&mut self, expected: String, actual: String) -> Part {
        self.found.push(Found {
            path: self.path.clone(),
            kind: Kind::Types {
                expected: expected.clone(),
                actual: actual.clone(),
            },
        });
        Part::Changed { expected, actual }
    }

    /// The items of two lists, such as the values of two groups.
    fn list(&mut self, of: Of<'_>, expected: &[TyId], actual: &[TyId]) -> List {
        let texts = |types: &[TyId], side| {
            let texts = types.iter().enumerate();
            let texts = texts
                .map(|(at, ty)| format!("{}{}", self.mode(of, side, at), self.writer.text(*ty)));
            texts.collect::<Vec<_>>()
        };
        let (expected_texts, actual_texts) =
            (texts(expected, Side::Expected), texts(actual, Side::Actual));
        if let Some(kind) = of.sizes(expected.len(), actual.len()) {
            let path = self.path.clone();
            self.found.push(Found { path, kind });
        }
        let mut items = Vec::new();
        for pairing in pairings(&expected_texts, &actual_texts) {
            let item = match pairing {
                Pairing::Both(at, other) => {
                    let (Some(expected), Some(actual)) = (expected.get(at), actual.get(other))
                    else {
                        continue;
                    };
                    self.path.push(of.step(at));
                    let part = self.item(of, (at, *expected), (other, *actual));
                    self.path.pop();
                    Item { only: None, part }
                }
                Pairing::Only(side, at) => {
                    let texts = match side {
                        Side::Expected => &expected_texts,
                        Side::Actual => &actual_texts,
                    };
                    let text = texts.get(at).cloned().unwrap_or_default();
                    Item {
                        only: Some(side),
                        part: Part::Same(text),
                    }
                }
            };
            items.push(item);
        }
        let (open, close) = of.brackets(self.writer);
        List { open, items, close }
    }

    /// An item of two lists, with the word before a parameter that says whether the function keeps
    /// it (MODE-41).
    fn item(&mut self, of: Of<'_>, expected: (usize, TyId), actual: (usize, TyId)) -> Part {
        let modes = (
            self.mode(of, Side::Expected, expected.0),
            self.mode(of, Side::Actual, actual.0),
        );
        let (expected, actual) = (expected.1, actual.1);
        if modes.0 == modes.1 {
            let part = self.part(expected, actual);
            if modes.0.is_empty() {
                return part;
            }
            return Part::Sequence(vec![Part::Same(modes.0.to_owned()), part]);
        }
        let expected_text = format!("{}{}", modes.0, self.writer.text(expected));
        let actual_text = format!("{}{}", modes.1, self.writer.text(actual));
        // A function that leaves alone an argument that it could keep fits (MODE-17).
        let keeps_less = modes.1 == "local " || modes.0 == "kept ";
        if keeps_less
            && self.path.len() == 1
            && self.writer.text(expected) == self.writer.text(actual)
        {
            return Part::Fits {
                expected: expected_text,
                actual: actual_text,
            };
        }
        self.changed(expected_text, actual_text)
    }

    fn mode(&self, of: Of<'_>, side: Side, at: usize) -> &'static str {
        let Of::Function(functions) = of else {
            return "";
        };
        let function = match side {
            Side::Expected => functions.expected,
            Side::Actual => functions.actual,
        };
        self.writer.mode(function, at)
    }

    fn function(&mut self, expected: &Function, actual: &Function) -> Part {
        let of = Of::Function(Functions { expected, actual });
        let parameters = self.list(of, &expected.parameters, &actual.parameters);
        self.path.push(Step::Result);
        let result = self.part(expected.result, actual.result);
        self.path.pop();
        let effects = self.effects(expected.row, actual.row);
        let arrow = Part::Same(" -> ".to_owned());
        Part::Sequence(vec![Part::List(parameters), arrow, result, effects])
    }

    /// The effects of two functions. The function that is passed may have fewer than the type
    /// that is needed (EFF-09), and the rest of the checks say so if it has more.
    fn effects(&mut self, expected: TyId, actual: TyId) -> Part {
        let is_whole = self.path.is_empty();
        let (expected, actual) = (self.writer.effects(expected), self.writer.effects(actual));
        let text = |effects: &[String]| match effects {
            [] => String::new(),
            [only] => format!(" does {only}"),
            [_, _, ..] => format!(" does ({})", effects.join(", ")),
        };
        let (expected_text, actual_text) = (text(&expected), text(&actual));
        if expected_text == actual_text {
            return Part::Same(expected_text);
        }
        let not_in = |effects: &[String], other: &[String]| {
            let effects = effects.iter().filter(|effect| !other.contains(effect));
            effects.cloned().collect::<Vec<_>>()
        };
        let (extra, missing) = (not_in(&actual, &expected), not_in(&expected, &actual));
        if is_whole && extra.is_empty() {
            return Part::Fits {
                expected: expected_text,
                actual: actual_text,
            };
        }
        let path = self.path.clone();
        self.found.push(Found {
            path,
            kind: Kind::Effects { extra, missing },
        });
        match (&expected[..], &actual[..]) {
            ([], _) => Part::Only(Side::Actual, actual_text),
            (_, []) => Part::Only(Side::Expected, expected_text),
            ([expected], [actual]) => Part::Sequence(vec![
                Part::Same(" does ".to_owned()),
                Part::Changed {
                    expected: expected.clone(),
                    actual: actual.clone(),
                },
            ]),
            (_, _) if is_whole => several_effects(&expected, &actual, Missing::Allowed),
            (_, _) => several_effects(&expected, &actual, Missing::Problem),
        }
    }
}

/// What it means that a function does not have an effect of the type that is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// Nothing, because a function that is passed can have fewer (EFF-09).
    Allowed,
    /// The types differ.
    Problem,
}

/// The effects of two functions, of which one has several: first those that both have, then those
/// of one.
fn several_effects(expected: &[String], actual: &[String], is_missing: Missing) -> Part {
    let item = |only, text: &String| Item {
        only,
        part: Part::Same(text.clone()),
    };
    let (both, missing): (Vec<_>, Vec<_>) =
        expected.iter().partition(|effect| actual.contains(effect));
    let extra = actual.iter().filter(|effect| !expected.contains(effect));
    let missing = missing.into_iter().map(|text| {
        if is_missing == Missing::Problem {
            return item(Some(Side::Expected), text);
        }
        let part = Part::Fits {
            expected: text.clone(),
            actual: String::new(),
        };
        let only = Some(Side::Expected);
        Item { only, part }
    });
    let items = both.into_iter().map(|text| item(None, text));
    let items = items.chain(missing);
    let items = items.chain(extra.map(|text| item(Some(Side::Actual), text)));
    let (open, close) = (" does (".to_owned(), ")".to_owned());
    let items = items.collect();
    Part::List(List { open, items, close })
}

/// Two functions.
#[derive(Clone, Copy)]
struct Functions<'function> {
    expected: &'function Function,
    actual: &'function Function,
}

/// What a list belongs to.
#[derive(Clone, Copy)]
enum Of<'function> {
    /// A group of values.
    Group,
    /// The parameters of two functions.
    Function(Functions<'function>),
    /// The type arguments of a named type.
    Named(ItemId),
}

impl Of<'_> {
    fn step(self, at: usize) -> Step {
        match self {
            Self::Group => Step::Value(at),
            Self::Function(_) => Step::Parameter(at),
            Self::Named(of) => Step::Argument { of, position: at },
        }
    }

    /// The difference if the lists have different lengths.
    fn sizes(self, expected: usize, actual: usize) -> Option<Kind> {
        if expected == actual {
            return None;
        }
        match self {
            Self::Group => Some(Kind::Values { expected, actual }),
            Self::Function(_) => Some(Kind::Parameters { expected, actual }),
            // A named type always has as many type arguments as its declaration says.
            Self::Named(_) => None,
        }
    }

    fn brackets(self, writer: &Writer<'_, '_, Unifier>) -> (String, String) {
        match self {
            Self::Group => ("(".to_owned(), ")".to_owned()),
            Self::Function(_) => ("fn(".to_owned(), ")".to_owned()),
            Self::Named(item) => (format!("{}[", writer.name_of(item)), "]".to_owned()),
        }
    }
}
