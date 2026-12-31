//! Where an effect comes from. In `each(items, fn(x) { print_line(x) })`, the effect of `each` is that
//! of `print_line`, and that is the place that a message about it marks.

use asterion_resolve::{Expr, ExprId, LocalId, Pattern, Statement};
use asterion_span::{ItemId, Symbol};

use crate::checker::Checker;
use crate::code::effects::scopes::Performed;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// Something that the code of a closure performs.
#[derive(Debug, Clone)]
pub(crate) struct InClosure {
    pub(crate) closure: ExprId,
    pub(crate) performed: Performed,
}

impl Checker<'_, '_> {
    /// The innermost code that performs `effect`, where `performed` is a call that has it: a call
    /// in a closure that is passed to it, or a function that is passed to it by its name.
    pub(crate) fn source(&mut self, performed: &Performed, effect: TyId) -> Performed {
        let mut source = performed.clone();
        // Each one is inside of the one before.
        while let Some(inner) = self.passed_with(&source, effect) {
            source = inner;
        }
        source
    }

    /// What performs `effect` among the functions that are passed to a call.
    fn passed_with(&mut self, performed: &Performed, effect: TyId) -> Option<Performed> {
        let body = self.body;
        let call = &body.expressions[performed.call?].content;
        let (Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }) = call else {
            return None;
        };
        // A closure with a name performs what its code does when it is called.
        if let Expr::Call { function, .. } = call
            && let Expr::Local(local) = body.expressions[*function].content
            && let Some(closure) = self.closure_named(local)
        {
            return self.performed_in(closure, effect);
        }
        let mut arguments = arguments.iter();
        arguments.find_map(|argument| self.performed_by(argument.value, effect))
    }

    /// What performs `effect` in a function that is an argument.
    pub(crate) fn performed_by(&mut self, id: ExprId, effect: TyId) -> Option<Performed> {
        let content = &self.body.expressions[id].content;
        if let Expr::Closure(_) = content {
            return self.performed_in(id, effect);
        }
        if let Expr::Local(local) = content {
            let closure = self.closure_named(*local)?;
            return self.performed_in(closure, effect);
        }
        if let Expr::Function(ItemId { name, .. })
        | Expr::Operation { name, .. }
        | Expr::FunctionOf { name, .. } = content
        {
            return self.named(id, *name, effect);
        }
        None
    }

    /// The closure that a `let` gives a name.
    pub(crate) fn closure_named(&self, local: LocalId) -> Option<ExprId> {
        let blocks = self.body.expressions.iter().filter_map(|(_, expr)| {
            let Expr::Block { statements, .. } = &expr.content else {
                return None;
            };
            Some(statements.iter())
        });
        blocks.flatten().find_map(|statement| {
            let Statement::Let { pattern, value, .. } = statement else {
                return None;
            };
            let is_named = matches!(
                self.body.patterns[*pattern].content,
                Pattern::Variable(name, None) if name == local
            );
            let is_closure = matches!(self.body.expressions[*value].content, Expr::Closure(_));
            (is_named && is_closure).then_some(*value)
        })
    }

    /// The first code of a closure that performs `effect`.
    fn performed_in(&mut self, closure: ExprId, effect: TyId) -> Option<Performed> {
        let inside = self.found.in_closures.iter();
        let inside = inside.filter(|inside| inside.closure == closure);
        let inside: Vec<_> = inside.map(|inside| inside.performed.clone()).collect();
        inside
            .into_iter()
            .find(|performed| self.performs(performed, effect))
    }

    /// Whether some code has an effect that nothing catches before it gets out.
    pub(crate) fn performs(&mut self, performed: &Performed, effect: TyId) -> bool {
        let mut is_same = |other: TyId| self.unifier.compare(effect, other) == Comparison::Equal;
        if performed.caught.iter().any(|caught| is_same(*caught)) {
            return false;
        }
        let known = self.unifier.effects(performed.row).known;
        known
            .into_iter()
            .any(|other| self.unifier.compare(effect, other) == Comparison::Equal)
    }

    /// A function that is passed by its name, if it has `effect`.
    fn named(&mut self, id: ExprId, name: Symbol, effect: TyId) -> Option<Performed> {
        let ty = self.found.type_of(id)?;
        let Ty::Function(function) = self.unifier.get(ty) else {
            return None;
        };
        let performed = Performed {
            row: function.row,
            caught: Vec::new(),
            name: Some(name),
            operation: None,
            node: self.node(id),
            call: None,
        };
        self.performs(&performed, effect).then_some(performed)
    }
}
