//! Follows the values from outside through the code of one function (TYP-65).

use std::mem;

use asterion_check::{Checked, Ty};
use asterion_resolve::{
    Arm, Body, Clause, Expr, ExprId, LocalId, Primitive, ReturnClause, Statement, TextPart,
    UnaryOperator,
};
use asterion_span::{ItemId, UnorderedMap};

use crate::warnings::outside::found::{Found, Known};
use crate::warnings::outside::table::Source;
use crate::warnings::outside::taint::{Origins, Root, Step, Taint};

/// The code of one function and what the checker found out about it.
#[derive(Clone, Copy)]
pub(crate) struct Code<'code> {
    pub(crate) item: ItemId,
    pub(crate) body: &'code Body,
    pub(crate) checked: &'code Checked,
}

/// Whether the walk is in the code of the function, or in a closure inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Body,
    Closures,
}

/// A closure that is walked after the code around it, so that every check around it counts.
struct Waiting {
    closure: ExprId,
    /// The value of its first parameter, if a function of the standard library gives one.
    first: Taint,
}

/// The walk over one function.
pub(crate) struct Walk<'code, 'program> {
    pub(crate) code: Code<'code>,
    pub(crate) known: &'code Known<'program>,
    pub(crate) origins: Origins,
    pub(crate) locals: UnorderedMap<LocalId, Taint>,
    waiting: Vec<Waiting>,
    phase: Phase,
    returned: Taint,
    pub(crate) found: Found,
}

impl<'code, 'program> Walk<'code, 'program> {
    pub(crate) fn new(code: Code<'code>, known: &'code Known<'program>) -> Self {
        Self {
            code,
            known,
            origins: Origins::default(),
            locals: UnorderedMap::default(),
            waiting: Vec::new(),
            phase: Phase::Body,
            returned: Taint::default(),
            found: Found::default(),
        }
    }

    /// Walks the function, and then the closures in it.
    pub(crate) fn function(mut self) -> Found {
        let request = self.known.requests.get(&self.code.item).copied();
        for (position, parameter) in self.code.body.parameters.iter().enumerate() {
            let root = match request {
                Some(source) if position == 0 => Root::Source(source),
                Some(_) | None => Root::Parameter(position),
            };
            let taint = self.origins.root(root);
            self.locals.insert(*parameter, taint);
        }
        let value = self.expr(self.code.body.value);
        let result = value.with(&self.returned);
        for root in self.origins.unchecked(&result) {
            self.found.summary.give(root);
        }
        self.phase = Phase::Closures;
        let mut next = 0;
        while let Some(waiting) = self.waiting.get(next) {
            let (closure, first) = (waiting.closure, waiting.first.clone());
            self.closure(closure, &first);
            next = next.saturating_add(1);
        }
        self.found
    }

    fn closure(&mut self, id: ExprId, first: &Taint) {
        let Expr::Closure(closure) = &self.code.body.expressions[id].content else {
            return;
        };
        let clean = Taint::default();
        for (position, parameter) in closure.parameters.iter().enumerate() {
            let taint = if position == 0 { first } else { &clean };
            self.bind(parameter.pattern, taint);
        }
        self.expr(closure.value);
    }

    /// Walks a closure later, with `first` as the value of its first parameter.
    pub(crate) fn wait(&mut self, closure: ExprId, first: Taint) {
        self.waiting.push(Waiting { closure, first });
    }

    pub(crate) fn expr(&mut self, id: ExprId) -> Taint {
        match &self.code.body.expressions[id].content {
            Expr::Error(_)
            | Expr::Literal(_)
            | Expr::Function(_)
            | Expr::Const(_)
            | Expr::Constructor(_)
            | Expr::Operation { .. }
            | Expr::FunctionOf { .. }
            | Expr::Resume
            | Expr::Hole(_)
            // It has no value of the program in it.
            | Expr::NamedField(_)
            | Expr::Break
            | Expr::Continue => Taint::default(),
            Expr::Text(_)
            | Expr::Display(_)
            | Expr::Template { .. }
            | Expr::Embedded(_)
            | Expr::List { .. }
            | Expr::While { .. } => {
                self.made(id);
                Taint::default()
            }
            Expr::Local(_)
            | Expr::Tuple(_)
            | Expr::Record { .. }
            | Expr::Update { .. }
            | Expr::Field { .. }
            | Expr::Element { .. }
            | Expr::Question(_)
            | Expr::Closure(_)
            | Expr::Block { .. } => self.value(id),
            Expr::If { .. }
            | Expr::IfLet { .. }
            | Expr::WhileLet { .. }
            | Expr::Match { .. }
            | Expr::Handle { .. }
            | Expr::For { .. }
            | Expr::Return(_) => self.control(id),
            Expr::Binary { .. }
            | Expr::Unary { .. }
            | Expr::Index { .. }
            | Expr::Assign { .. }
            | Expr::Current(_)
            | Expr::Call { .. }
            | Expr::MethodCall { .. } => self.operation(id),
        }
    }

    /// Variables, and values that are built from others or taken from them.
    fn value(&mut self, id: ExprId) -> Taint {
        let content = &self.code.body.expressions[id].content;
        if let Expr::Local(local) = content {
            return self.locals.get(local).cloned().unwrap_or_default();
        }
        if let Expr::Tuple(elements) = content {
            let mut parts = Vec::new();
            for (position, element) in elements.iter().enumerate() {
                parts.push((element_step(position), self.expr(*element)));
            }
            return Taint::parts(parts);
        }
        if let Expr::Record { fields, .. } = content {
            let mut parts = Vec::new();
            for field in fields {
                parts.push((Step::Field(field.name), self.expr(field.value)));
            }
            return Taint::parts(parts);
        }
        if let Expr::Update { base, fields } = content {
            let mut taint = self.expr(*base);
            for field in fields {
                let value = self.expr(field.value);
                taint = taint.replaced(Step::Field(field.name), value);
            }
            return taint;
        }
        if let Expr::Field { value, name } = content {
            let value = self.expr(*value);
            return self.origins.take(&value, Step::Field(*name));
        }
        if let Expr::Element { value, position } = content {
            let value = self.expr(*value);
            return self.origins.take(&value, Step::Element(*position));
        }
        if let Expr::Question(value) = content {
            return self.expr(*value);
        }
        if let Expr::Block { statements, value } = content {
            return self.block(statements, *value);
        }
        // A closure runs later, if at all.
        self.wait(id, Taint::default());
        Taint::default()
    }

    /// Code that chooses what runs.
    fn control(&mut self, id: ExprId) -> Taint {
        let content = &self.code.body.expressions[id].content;
        if let Expr::If {
            condition,
            then,
            otherwise,
        } = content
        {
            self.expr(*condition);
            return self.either(*then, *otherwise);
        }
        if let Expr::IfLet {
            pattern,
            value,
            then,
            otherwise,
        } = content
        {
            self.compared(*pattern, *value);
            return self.either(*then, *otherwise);
        }
        if let Expr::WhileLet {
            pattern,
            value,
            body,
        } = content
        {
            self.compared(*pattern, *value);
            self.expr(*body);
        }
        if let Expr::Match { value, arms } = content {
            return self.arms(*value, arms);
        }
        if let Expr::Handle {
            value,
            clauses,
            on_return,
        } = content
        {
            return self.handle(*value, clauses, on_return.as_ref());
        }
        if let Expr::For {
            pattern,
            items,
            body,
            ..
        } = content
        {
            let items = self.expr(*items);
            let item = self.origins.take(&items, Step::Item);
            self.bind(*pattern, &item);
            self.expr(*body);
        }
        if let Expr::Return(value) = content {
            let value = value.map(|value| self.expr(value)).unwrap_or_default();
            if self.phase == Phase::Body {
                self.returned = mem::take(&mut self.returned).with(&value);
            }
        }
        Taint::default()
    }

    /// Operators, positions, changes, and calls.
    fn operation(&mut self, id: ExprId) -> Taint {
        let content = &self.code.body.expressions[id].content;
        if let Expr::Binary {
            operator,
            left,
            right,
        } = content
        {
            return self.binary(*operator, [*left, *right], id);
        }
        if let Expr::Unary { operator, operand } = content {
            let operand = self.expr(*operand);
            return match operator {
                UnaryOperator::Negate => operand.whole(),
                UnaryOperator::Not => Taint::default(),
            };
        }
        if let Expr::Index { value, position } = content {
            return self.index(id, *value, *position);
        }
        if let Expr::Current(place) = content {
            return self.current(*place);
        }
        if let Expr::Assign { place, value } = content {
            self.assign(*place, *value);
            return Taint::default();
        }
        if let Expr::Call {
            function,
            arguments,
        } = content
        {
            return self.call(id, *function, arguments);
        }
        if let Expr::MethodCall {
            receiver,
            arguments,
            ..
        } = content
        {
            return self.method(id, *receiver, arguments);
        }
        Taint::default()
    }

    /// Walks the parts of values that the program makes itself, such as texts and arrays.
    fn made(&mut self, id: ExprId) {
        let content = &self.code.body.expressions[id].content;
        let mut parts = Vec::new();
        if let Expr::Text(text) = content {
            for part in text {
                if let TextPart::Value(value) = part {
                    parts.push(*value);
                }
            }
        }
        if let Expr::Display(value) | Expr::Embedded(value) = content {
            parts.push(*value);
        }
        if let Expr::Template { arguments, .. } = content {
            parts.extend(arguments.iter().map(|argument| argument.value));
        }
        if let Expr::List { elements, rest } = content {
            parts.extend(elements.iter().chain(rest));
        }
        if let Expr::While { condition, body } = content {
            parts.extend([*condition, *body]);
        }
        for part in parts {
            self.expr(part);
        }
    }

    fn block(&mut self, statements: &[Statement], value: Option<ExprId>) -> Taint {
        for statement in statements {
            match statement {
                Statement::Let {
                    pattern,
                    value,
                    otherwise: Some(otherwise),
                    ..
                } => {
                    self.compared(*pattern, *value);
                    self.expr(*otherwise);
                }
                Statement::Let { pattern, value, .. } => {
                    let taint = self.expr(*value);
                    self.bind(*pattern, &taint);
                }
                Statement::Defer(value) | Statement::Expression(value) => {
                    self.expr(*value);
                }
            }
        }
        value.map(|value| self.expr(value)).unwrap_or_default()
    }

    fn either(&mut self, then: ExprId, otherwise: Option<ExprId>) -> Taint {
        let then = self.expr(then);
        let otherwise = otherwise.map(|value| self.expr(value)).unwrap_or_default();
        then.with(&otherwise)
    }

    fn arms(&mut self, value: ExprId, arms: &[Arm]) -> Taint {
        let taint = self.expr(value);
        if arms.iter().any(|arm| self.has_literal(arm.pattern)) {
            self.origins.look(&taint);
        }
        let mut result = Taint::default();
        for arm in arms {
            self.bind(arm.pattern, &taint);
            if let Some(guard) = arm.guard {
                self.expr(guard);
            }
            result = result.with(&self.expr(arm.value));
        }
        result
    }

    /// A handler. The clauses for an effect whose calls come from a request get the arguments of
    /// the request.
    fn handle(
        &mut self,
        value: ExprId,
        clauses: &[Clause],
        on_return: Option<&ReturnClause>,
    ) -> Taint {
        let handled = self.expr(value);
        let received = self.known.handlers.get(&self.code.item);
        let mut result = match on_return {
            Some(clause) => {
                self.bind(clause.pattern, &handled);
                self.expr(clause.value)
            }
            None => handled,
        };
        for clause in clauses {
            let effect = clause.effect.as_ref().ok().map(|effect| effect.effect);
            let is_received =
                effect.is_some_and(|effect| received.is_some_and(|all| all.contains(&effect)));
            for parameter in &clause.parameters {
                let taint = if is_received {
                    self.origins.root(Root::Source(Source::Request))
                } else {
                    Taint::default()
                };
                self.bind(*parameter, &taint);
            }
            result = result.with(&self.expr(clause.value));
        }
        result
    }

    pub(crate) fn ty(&self, id: ExprId) -> Option<&Ty> {
        let checked = self.code.checked;
        checked
            .expressions
            .get(&id)
            .map(|ty| checked.types.get(*ty))
    }

    pub(crate) fn is_whole_number(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Primitive(primitive)) if primitive.integer_range().is_some())
    }

    pub(crate) fn is_array(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Array(_)))
    }

    pub(crate) fn is_bool(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Primitive(Primitive::Bool)))
    }
}

/// The step to the element of a tuple at `position`.
pub(crate) fn element_step(position: usize) -> Step {
    Step::Element(u32::try_from(position).unwrap_or(u32::MAX))
}
