//! Which variables a closure shares with the code around it while they can change (EFF-59).
//!
//! A closure that changes a variable of the code around it can give something else each time, and so
//! can one that reads a variable which changes while the closure can still be called. Any other closure
//! behaves as if it had copied the values of its variables when it was made.

use asterion_resolve::{Body, Expr, ExprId, LocalId, Located, Mutability, Statement};
use asterion_span::{NodeId, UnorderedMap};

use crate::code::effects::tasks::tree;
use crate::code::effects::tasks::tree::Tree;
use crate::types::mismatch::Because;

/// What a closure does with a variable that it shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum How {
    Changes,
    /// It only reads the variable, which other code changes at this place.
    Reads {
        changed: NodeId,
    },
}

/// A variable that a closure shares.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shared {
    pub(crate) variable: LocalId,
    pub(crate) how: How,
    /// Where the closure changes it, or reads it if it does not change it.
    pub(crate) node: NodeId,
}

/// What closures share, and where they go.
#[derive(Default)]
pub(crate) struct Shares {
    pub(super) all: Vec<Shared>,
    /// Why each closure has the type that the code around it wants.
    pub(super) because: UnorderedMap<ExprId, Because>,
}

/// An assignment to a variable or to a part of it.
struct Change {
    variable: LocalId,
    at: ExprId,
}

/// The code of a declaration that has both closures and variables that can change.
pub(crate) struct Sharing<'body> {
    tree: Tree<'body>,
    /// When each expression has its value, if the code runs once from the start to the end.
    order: UnorderedMap<ExprId, usize>,
    changes: Vec<Change>,
    /// Where each variable is declared. A parameter of the declaration is not here.
    owners: UnorderedMap<LocalId, ExprId>,
}

impl<'body> Sharing<'body> {
    /// `None` if no closure can share a variable that changes.
    pub(crate) fn of(body: &'body Body) -> Option<Self> {
        let mut locals = body.locals.iter();
        let mut expressions = body.expressions.iter();
        let can_change = locals.any(|(_, local)| local.mutability == Mutability::Mutable);
        let has_closure =
            can_change && expressions.any(|(_, expr)| matches!(expr.content, Expr::Closure(_)));
        if !has_closure {
            return None;
        }
        let tree = Tree::new(body);
        let mut owners = UnorderedMap::default();
        for binding in &tree.bindings {
            owners.insert(binding.local, binding.owner);
        }
        let mut sharing = Self {
            owners,
            tree,
            order: UnorderedMap::default(),
            changes: Vec::new(),
        };
        sharing.follow();
        Some(sharing)
    }

    /// The variables from outside that the code of a closure shares itself, each once. What closures
    /// inside of it share is not here: it counts where they are called.
    pub(crate) fn shared_by(&self, closure: ExprId) -> Vec<Shared> {
        let body = self.tree.body;
        let mut shared: Vec<Shared> = Vec::new();
        let mut open = tree::parts(body, closure);
        while let Some(id) = open.pop() {
            if let Some(used) = self.use_at(id, closure) {
                let mut known = shared.iter_mut();
                match known.find(|known| known.variable == used.variable) {
                    Some(known) if known.how != How::Changes && used.how == How::Changes => {
                        *known = used;
                    }
                    Some(_) => {}
                    None => shared.push(used),
                }
            }
            if !matches!(body.expressions[id].content, Expr::Closure(_)) {
                let mut inside = tree::parts(body, id);
                inside.reverse();
                open.extend(inside);
            }
        }
        shared
    }

    /// Whether a variable ends before the closure around it does, so that nobody outside of the
    /// closure knows of it.
    pub(crate) fn ends_in(&self, variable: LocalId, closure: ExprId) -> bool {
        let owner = self.owners.get(&variable);
        owner.is_some_and(|owner| self.tree.is_inside(*owner, closure))
    }

    /// What `id` does with a variable from outside of `closure`, if the variable can change while the
    /// closure can still be called.
    fn use_at(&self, id: ExprId, closure: ExprId) -> Option<Shared> {
        let Located { content, node } = &self.tree.body.expressions[id];
        let (variable, how) = if let Expr::Assign { place, .. } = content {
            (self.changed(*place)?, How::Changes)
        } else if let Expr::Local(local) = content {
            let changed = self.change_of(*local, closure)?;
            (*local, How::Reads { changed })
        } else {
            return None;
        };
        (!self.ends_in(variable, closure)).then_some(Shared {
            variable,
            how,
            node: *node,
        })
    }

    /// The variable that an assignment to `place` changes, as `a` in `a.b[2] = c`.
    fn changed(&self, place: ExprId) -> Option<LocalId> {
        let mut part = place;
        loop {
            let content = &self.tree.body.expressions[part].content;
            if let Expr::Local(local) = *content {
                return Some(local);
            }
            let (Expr::Field { value, .. }
            | Expr::Element { value, .. }
            | Expr::Index { value, .. }) = *content
            else {
                return None;
            };
            part = value;
        }
    }

    /// Notes the order of the code, and what it changes.
    fn follow(&mut self) {
        let body = self.tree.body;
        let mut count = 0;
        let mut open = vec![Step::Begin(body.value)];
        while let Some(step) = open.pop() {
            match step {
                Step::Begin(id) => {
                    open.push(Step::End(id));
                    let parts = in_order(body, id).into_iter().rev();
                    open.extend(parts.map(Step::Begin));
                }
                Step::End(id) => {
                    self.order.insert(id, count);
                    count += 1;
                    if let Expr::Assign { place, .. } = body.expressions[id].content
                        && let Some(variable) = self.changed(place)
                    {
                        self.changes.push(Change { variable, at: id });
                    }
                }
            }
        }
    }

    /// Where a variable can change while a closure can still be called.
    fn change_of(&self, variable: LocalId, closure: ExprId) -> Option<NodeId> {
        let call = self.call_with(closure);
        let mut changes = self.changes.iter();
        let change = changes.find(|change| {
            change.variable == variable
                && (self.is_later(change.at, closure, call)
                    || self.is_repeated(change, closure, call))
        })?;
        Some(self.tree.body.expressions[change.at].node)
    }

    /// The call that gets a closure as an argument. Nobody can call the closure after it, because the
    /// closure shares a variable and is `local` (MODE-20).
    fn call_with(&self, closure: ExprId) -> Option<ExprId> {
        let around = *self.tree.around(closure).first()?;
        let content = &self.tree.body.expressions[around].content;
        matches!(content, Expr::Call { .. } | Expr::MethodCall { .. }).then_some(around)
    }

    /// Whether the code at `change` comes after a closure, and before the end of the call that gets it.
    fn is_later(&self, change: ExprId, closure: ExprId, call: Option<ExprId>) -> bool {
        self.order.get(&change) > self.order.get(&closure)
            && call.is_none_or(|call| self.tree.is_inside(change, call))
    }

    /// Whether code that can run while a closure can be called changes a variable from outside of it,
    /// so that the order in the text says nothing: another closure, a clause of a `handle`, or a loop
    /// around both.
    fn is_repeated(&self, change: &Change, closure: ExprId, call: Option<ExprId>) -> bool {
        let is_outside = |id: &ExprId| !self.ends_in(change.variable, *id);
        // Code in another closure runs wherever that one is called, also while a `handle` or another call
        // that is not around it in the text goes on.
        let mut around = self.tree.around(closure).into_iter().filter(is_outside);
        let is_anywhere =
            around.any(|id| matches!(self.tree.body.expressions[id].content, Expr::Closure(_)));
        let mut around = self.tree.around(change.at).into_iter().filter(is_outside);
        around.any(|id| {
            let content = &self.tree.body.expressions[id].content;
            if let Expr::Closure(_) = content {
                let both = call.zip(self.call_with(id));
                return is_anywhere
                    || both.is_none_or(|(call, other)| {
                        self.tree.is_inside(call, other) || self.tree.is_inside(other, call)
                    });
            }
            if let Expr::Handle { clauses, .. } = content {
                let is_in_clause = |inner| {
                    let mut clauses = clauses.iter();
                    clauses.any(|clause| self.tree.is_inside(inner, clause.value))
                };
                let is_during = is_anywhere || self.tree.is_inside(closure, id);
                return is_in_clause(closure) || is_in_clause(change.at) && is_during;
            }
            let is_loop = matches!(
                content,
                Expr::For { .. } | Expr::While { .. } | Expr::WhileLet { .. }
            );
            is_loop && call.is_none() && self.tree.is_inside(closure, id)
        })
    }
}

/// Where a walk through the code is.
enum Step {
    Begin(ExprId),
    End(ExprId),
}

/// The parts of an expression in the order in which they run: what is deferred runs at the end of its
/// block, the last one first (EXP-33).
fn in_order(body: &Body, id: ExprId) -> Vec<ExprId> {
    let Expr::Block { statements, value } = &body.expressions[id].content else {
        return tree::parts(body, id);
    };
    let mut parts = Vec::new();
    let mut deferred = Vec::new();
    for statement in statements {
        match *statement {
            Statement::Let {
                value, otherwise, ..
            } => parts.extend([value].into_iter().chain(otherwise)),
            Statement::Defer(value) => deferred.push(value),
            Statement::Expression(value) => parts.push(value),
        }
    }
    parts.extend(*value);
    parts.extend(deferred.into_iter().rev());
    parts
}
