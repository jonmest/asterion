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
    lines: UnorderedMap<ExprId, (u32, Within, Listed)>,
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
                let listed = if can_panic(expression) {
                    Listed::Yes
                } else {
                    Listed::No
                };
                lines.insert(id, (line, within, listed));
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
        }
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
        })
    }

    /// The place of any expression that is code of the program, and whether a panic can list it.
    #[must_use]
    pub fn of_code(&self, id: ExprId) -> Option<(Place, Listed)> {
        let (line, within, listed) = *self.lines.get(&id)?;
        let function = match within {
            Within::Itself => self.name.clone(),
            Within::Closure => format!("a function in {}", self.name),
            Within::Clause => format!("a handler in {}", self.name),
        };
        let place = Place {
            function,
            file: self.file.clone(),
            line,
        };
        Some((place, listed))
    }
}

/// Whether an expression calls something, or can panic itself.
fn can_panic(expression: &Expr) -> bool {
    matches!(
        expression,
        Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::BuiltIn { .. }
            | Expr::Perform { .. }
            | Expr::Join(_)
            | Expr::Arithmetic { place: Some(_), .. }
            | Expr::Negate { place: Some(_), .. }
    )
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
