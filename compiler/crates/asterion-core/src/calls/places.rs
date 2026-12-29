//! Where the code of a body is in the code of the program, for the calls that a panic lists
//! (MODE-42) and for what a task does now (PRG-55, PRG-56). The places are beside the body and not
//! in it, so the code itself has no places (ARC-03).

use asterion_span::{FileId, UnorderedMap, UnorderedSet};

use crate::in_place;
use crate::tree::{Body, Expr, ExprId, Handler};

/// The places of the expressions in a body.
///
/// A body of the standard library has none, because its lines say nothing to the person who wrote
/// the program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// The function or test, as the program names it, such as `orders.total`.
    name: String,
    /// The path of the file in its package.
    file: String,
    /// The line that the function or test starts in.
    start: Option<u32>,
    /// The line of each expression, which function in the body it is in, and whether a panic lists
    /// it.
    lines: UnorderedMap<ExprId, Line>,
    /// The code of others that came to the place of a call in this body.
    others: Vec<Other>,
}

/// Where an expression is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Line {
    /// Counted from 1.
    number: u32,
    within: Within,
    listed: Listed,
    /// The position in `others`, for code that came to the place of a call, or that a closure had
    /// which did.
    other: Option<usize>,
}

/// A function whose code came to the place of a call.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Other {
    /// Its name and its file, if they are not those of the body.
    named: Option<(String, String)>,
    /// The call. `None` for code of a closure in it, which is still a function of its own.
    call: Option<Line>,
}

/// An expression that came to the place of a call.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moved {
    pub(crate) id: ExprId,
    pub(crate) listed: Listed,
    /// Whether it is in a closure, and so not in the place itself.
    pub(crate) is_later: bool,
}

/// Which function in a body some code belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Within {
    /// The function or test itself.
    Itself,
    /// A function without a name in it.
    Closure,
    /// A clause of a `handle` in it.
    Clause,
}

/// Whether a panic can list the place of some code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Listed {
    /// It calls something, or can panic itself.
    Yes,
    /// It does neither, so only a task that runs can be there.
    No,
}

/// The place of some code, as a panic lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    /// The function that the code is in, as the program names it.
    pub function: String,
    /// The path of the file in its package.
    pub file: String,
    /// The line, counted from 1.
    pub line: u32,
    /// The call that this code is in the place of, if there is one (TYP-84).
    pub inside: Option<Box<Inside>>,
}

/// A call that other code is in the place of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Inside {
    /// Where it is.
    pub place: Place,
    /// Whether a panic can list it.
    pub listed: Listed,
}

/// A place in the code that notes when the program comes to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    /// Its file.
    pub file: FileId,
    /// Its line, counted from 1.
    pub line: u32,
}

impl Places {
    /// Whether the body is one of the standard library.
    #[must_use]
    pub(crate) fn is_of_library(&self) -> bool {
        self.name.is_empty()
    }

    /// The places of the code in `body`, which belongs to the function or test `name` in `file`,
    /// and starts in the line `start`.
    /// `line_of` gives the line of an expression, if the code has it. A call that only Core has is
    /// at the line of the expression around it.
    #[must_use]
    pub fn new(
        body: &Body,
        name: String,
        file: String,
        start: Option<u32>,
        line_of: impl Fn(ExprId) -> Option<u32>,
    ) -> Self {
        let mut lines = UnorderedMap::default();
        let mut found = UnorderedSet::default();
        let mut left = vec![(body.value, None, Within::Itself)];
        while let Some((id, around, within)) = left.pop() {
            // More than one expression can refer to this one.
            if !found.insert(id) {
                continue;
            }
            let line = line_of(id).or(around);
            let expression = &body.expressions[id];
            if let Some(line) = line {
                let listed = listed(expression);
                let line = Line {
                    number: line,
                    within,
                    listed,
                    other: None,
                };
                lines.insert(id, line);
            }
            let inside = inside(expression).into_iter();
            // `load(id).map_err(Broke)?` fails in a clause that the program does not have.
            let is_written = |(id, own): &(ExprId, Option<Within>)| {
                *own != Some(Within::Clause)
                    || line_of(*id).is_some()
                    || !matches!(body.expressions[*id], Expr::Perform { .. })
            };
            let inside = inside.filter(is_written);
            left.extend(inside.map(|(id, own)| (id, line, own.unwrap_or(within))));
        }
        Self {
            name,
            file,
            start,
            lines,
            others: Vec::new(),
        }
    }

    /// Notes that an expression is code of another function, where it was `was` in `from`, and that
    /// this code is in the place of `call`. Code of the standard library is at the line of the call.
    pub(crate) fn put(&mut self, moved: Moved, call: ExprId, from: (&Self, ExprId)) {
        let Some(call) = self.lines.get(&call).copied() else {
            return;
        };
        let (from, was) = from;
        let Some(line) = from.lines.get(&was) else {
            self.at_call(moved, call);
            return;
        };
        let other = Some(self.other(Other {
            named: Some((from.name.clone(), from.file.clone())),
            call: (!moved.is_later).then_some(call),
        }));
        self.lines.insert(moved.id, Line { other, ..*line });
    }

    /// Notes that an expression is code of a closure that is in the place of `call` now.
    pub(crate) fn put_inside(&mut self, moved: Moved, call: ExprId) {
        let Some(call) = self.lines.get(&call).copied() else {
            return;
        };
        let Some(line) = self.lines.get(&moved.id).copied() else {
            self.at_call(moved, call);
            return;
        };
        let named = line.other.and_then(|other| self.others.get(other));
        let named = named.and_then(|other| other.named.clone());
        let other = Some(self.other(Other {
            named,
            call: Some(call),
        }));
        self.lines.insert(moved.id, Line { other, ..line });
    }

    /// Code without a place of its own, as that of the standard library, is at the call.
    fn at_call(&mut self, moved: Moved, call: Line) {
        let listed = match moved.listed {
            Listed::Yes => call.listed,
            Listed::No => Listed::No,
        };
        if !moved.is_later {
            self.lines.insert(moved.id, Line { listed, ..call });
        }
    }

    /// Notes that an expression is where another one is.
    pub(crate) fn same(&mut self, id: ExprId, other: ExprId) {
        if let Some(line) = self.lines.get(&other).copied() {
            self.lines.insert(id, line);
        }
    }

    fn other(&mut self, other: Other) -> usize {
        // The code of one function comes with one expression after the other.
        if self.others.last() != Some(&other) {
            self.others.push(other);
        }
        self.others.len() - 1
    }

    /// The place of an expression, if it can panic and is code of the program.
    #[must_use]
    pub fn get(&self, id: ExprId) -> Option<Place> {
        let (place, listed) = self.of_code(id)?;
        (listed == Listed::Yes).then_some(place)
    }

    /// The place where the function or test starts, if it is code of the program.
    #[must_use]
    pub fn start(&self) -> Option<Place> {
        Some(Place {
            function: self.name.clone(),
            file: self.file.clone(),
            line: self.start?,
            inside: None,
        })
    }

    /// The place of any expression that is code of the program, and whether a panic can list it.
    #[must_use]
    pub fn of_code(&self, id: ExprId) -> Option<(Place, Listed)> {
        let line = self.lines.get(&id)?;
        Some((self.place(line), line.listed))
    }

    fn place(&self, line: &Line) -> Place {
        let other = line.other.and_then(|other| self.others.get(other));
        let own = (&self.name, &self.file);
        let named = other.and_then(|other| other.named.as_ref());
        let (name, file) = named.map_or(own, |(name, file)| (name, file));
        let call = other.and_then(|other| other.call.as_ref());
        Place {
            function: match line.within {
                Within::Itself => name.clone(),
                Within::Closure => format!("a function in {name}"),
                Within::Clause => format!("a handler in {name}"),
            },
            file: file.clone(),
            line: line.number,
            inside: call.map(|call| {
                Box::new(Inside {
                    place: self.place(call),
                    listed: call.listed,
                })
            }),
        }
    }
}

/// Whether a panic can list an expression: it calls something, or can panic itself.
pub(crate) fn listed(expression: &Expr) -> Listed {
    let is_listed = matches!(
        expression,
        Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::BuiltIn { .. }
            | Expr::Perform { .. }
            | Expr::Join(_)
            | Expr::Arithmetic { place: Some(_), .. }
            | Expr::Negate { place: Some(_), .. }
    );
    if is_listed { Listed::Yes } else { Listed::No }
}

/// The expressions directly inside of one, and the function that they belong to if it is another
/// one than that of the expression.
fn inside(expression: &Expr) -> Vec<(ExprId, Option<Within>)> {
    let own = if matches!(expression, Expr::Closure { .. }) {
        Some(Within::Closure)
    } else {
        None
    };
    let links = in_place::children(expression).into_iter();
    let mut all: Vec<_> = links.map(|link| (link.expr, own)).collect();
    if let Expr::Handle { handlers, .. } = expression {
        for (id, within) in &mut all {
            if is_clause(handlers, *id) {
                *within = Some(Within::Clause);
            }
        }
    }
    all
}

fn is_clause(handlers: &[Handler], id: ExprId) -> bool {
    let mut clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
    clauses.any(|clause| clause.value == id)
}
