//! Copies code from one body into another, or to another place in the same one.

use std::mem;

use asterion_span::UnorderedMap;

use crate::calls::{self, Moved};
use crate::copies::closures::returns::Exit;
use crate::in_place;
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, LoopId, PatternId, VariableId};
use crate::ty::Ty;

/// What a parameter of a function is at a call.
#[derive(Debug, Clone, Copy)]
pub(super) enum Argument {
    /// A variable of the body around the call.
    Variable(VariableId),
    /// A closure or a function as a value, which only its calls use.
    Function(ExprId),
}

/// A call through a parameter, in the copy, and the function that the parameter is.
#[derive(Debug, Clone, Copy)]
pub(super) struct Known {
    pub(super) apply: ExprId,
    pub(super) function: ExprId,
}

/// Some code on its way into a body.
pub(super) struct Graft<'body> {
    pub(super) from: &'body Body,
    pub(super) into: &'body mut Body,
    pub(super) arguments: UnorderedMap<VariableId, Argument>,
    /// The number of the first loop of the copy.
    pub(super) loops: usize,
    /// What `return` is, outside of closures.
    pub(super) exit: Option<Exit>,
    /// What catches the failures of the call that the code is for.
    pub(super) handlers: Box<[VariableId]>,
    pub(super) variables: UnorderedMap<VariableId, VariableId>,
    /// The expressions of the copy, each with the one that it was.
    pub(super) copied: Vec<Copied>,
    /// The copy of each, because more than one expression can refer to one.
    copies: UnorderedMap<ExprId, ExprId>,
    pub(super) known: Vec<Known>,
    /// How many closures the code is in that is copied now.
    closures: usize,
}

/// An expression of a copy.
#[derive(Debug, Clone, Copy)]
pub(super) struct Copied {
    pub(super) was: ExprId,
    pub(super) is: ExprId,
    /// Whether it is in a closure.
    pub(super) is_later: bool,
}

impl<'body> Graft<'body> {
    pub(super) fn new(from: &'body Body, into: &'body mut Body) -> Self {
        let loops = loops_of(into);
        Self {
            from,
            into,
            arguments: UnorderedMap::default(),
            loops,
            exit: None,
            handlers: Box::default(),
            variables: UnorderedMap::default(),
            copied: Vec::new(),
            copies: UnorderedMap::default(),
            known: Vec::new(),
            closures: 0,
        }
    }

    /// Copies an expression with everything in it.
    pub(super) fn expr(&mut self, id: ExprId) -> ExprId {
        if let Some(copy) = self.copies.get(&id) {
            return *copy;
        }
        let mut copy = self.from.expressions[id].clone();
        if let Expr::Variable(variable) = copy
            && let Some(Argument::Function(function)) = self.arguments.get(&variable)
        {
            return *function;
        }
        self.own_parts(&mut copy);
        let exit = self.exit;
        if let Expr::Closure { .. } = copy {
            // Its `return`s end the closure, and whoever calls it says what catches failures.
            self.exit = None;
            let handlers = mem::take(&mut self.handlers);
            self.closures += 1;
            self.children(&mut copy);
            self.closures -= 1;
            (self.exit, self.handlers) = (exit, handlers);
        } else {
            self.children(&mut copy);
        }
        if let (Expr::Return(value), Some(exit)) = (&copy, exit) {
            copy = exit.leave(self.into, *value);
        }
        let known = if let Expr::Apply { function, .. } = &copy
            && let Expr::Apply { function: was, .. } = self.from.expressions[id]
            && let Expr::Variable(variable) = self.from.expressions[was]
            && let Some(Argument::Function(_)) = self.arguments.get(&variable)
        {
            Some(*function)
        } else {
            None
        };
        let is = self.into.expressions.alloc(copy);
        self.copied.push(Copied {
            was: id,
            is,
            is_later: self.closures > 0,
        });
        self.copies.insert(id, is);
        self.known.extend(known.map(|function| Known {
            apply: is,
            function,
        }));
        is
    }

    fn children(&mut self, expression: &mut Expr) {
        for child in in_place::children_mut(expression) {
            *child = self.expr(*child);
        }
    }

    /// Gives the variables, patterns, and loops of an expression their numbers in the copy.
    fn own_parts(&mut self, expression: &mut Expr) {
        match expression {
            Expr::Variable(variable)
            | Expr::Assign { variable, .. }
            | Expr::Try {
                handler: variable, ..
            } => *variable = self.variable(*variable),
            Expr::Block { steps, .. } => {
                for step in steps {
                    step.pattern = self.pattern(step.pattern);
                }
            }
            Expr::Match { arms, .. } => {
                for arm in arms {
                    arm.pattern = self.pattern(arm.pattern);
                }
            }
            Expr::Closure { parameters, .. } => {
                for parameter in parameters {
                    *parameter = self.variable(*parameter);
                }
            }
            Expr::Loop { id, .. } | Expr::Break(id) | Expr::Continue(id) => {
                *id = LoopId(id.0 + self.loops);
            }
            Expr::Call { effects, .. }
            | Expr::Apply { effects, .. }
            | Expr::BuiltIn { effects, .. }
            | Expr::Perform { effects, .. } => {
                for handler in &mut effects.handlers {
                    *handler = self.variable(*handler);
                }
                catch(self.into, effects, &self.handlers);
            }
            Expr::Literal(_)
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::Join(_)
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Return(_)
            | Expr::Panic(_) => {}
        }
    }

    pub(super) fn variable(&mut self, variable: VariableId) -> VariableId {
        if let Some(Argument::Variable(outside)) = self.arguments.get(&variable) {
            return *outside;
        }
        if let Some(known) = self.variables.get(&variable) {
            return *known;
        }
        let copy = self.from.variables[variable].clone();
        let copy = self.into.variables.alloc(copy);
        self.variables.insert(variable, copy);
        copy
    }

    fn pattern(&mut self, id: PatternId) -> PatternId {
        let mut copy = self.from.patterns[id].clone();
        match &mut copy {
            Pattern::Any | Pattern::Literal(_) => {}
            Pattern::Variable(variable, inner) => {
                *variable = self.variable(*variable);
                if let Some(inner) = inner {
                    *inner = self.pattern(*inner);
                }
            }
            Pattern::Tuple(parts) | Pattern::Or(parts) => {
                for part in parts {
                    *part = self.pattern(*part);
                }
            }
            Pattern::Array { elements, rest, .. } => {
                for element in elements.iter_mut().chain(rest) {
                    *element = self.pattern(*element);
                }
            }
            Pattern::Fields { fields, .. } => {
                for field in fields {
                    field.pattern = self.pattern(field.pattern);
                }
            }
            Pattern::Wrapped(inner) => *inner = self.pattern(*inner),
        }
        self.into.patterns.alloc(copy)
    }
}

/// Tells the copied code of a function that it is in the place of a call now.
pub(super) fn note_places(body: &mut Body, copied: &[Copied], call: ExprId, from: &Body) {
    for copy in copied {
        let moved = Moved {
            id: copy.is,
            listed: calls::listed(&body.expressions[copy.is]),
            is_later: copy.is_later,
        };
        body.places.put(moved, call, (&from.places, copy.was));
    }
}

/// Adds what catches the failures of a call to the effects of code that came to its place.
pub(super) fn catch(body: &Body, effects: &mut Effects, handlers: &[VariableId]) {
    let Ty::Row(row) = &effects.row else {
        return;
    };
    let ty = |handler: &VariableId| &body.variables[*handler].ty;
    let missing = handlers.iter().filter(|handler| {
        let is_caught = effects.handlers.iter().any(|own| ty(own) == ty(handler));
        row.contains(ty(handler)) && !is_caught
    });
    let missing: Vec<_> = missing.copied().collect();
    if !missing.is_empty() {
        effects.handlers = [&effects.handlers[..], &missing].concat().into();
    }
}

/// The number that no loop in a body has, and none after it.
pub(crate) fn loops_of(body: &Body) -> usize {
    let loops = body.expressions.iter().map(|(_, expression)| {
        if let Expr::Loop { id, .. } = expression {
            id.0 + 1
        } else {
            0
        }
    });
    loops.max().unwrap_or(0)
}
