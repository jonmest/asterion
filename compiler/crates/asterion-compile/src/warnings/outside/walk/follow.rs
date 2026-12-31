//! Follows the values from outside through the code of one function, in the order in which it runs, with
//! what the comparisons on the way say about them (TYP-65).

use std::mem;
use std::ops::Range;

use asterion_check::{Checked, Ty, TyId};
use asterion_resolve::{
    Body, Expr, ExprId, Literal, LocalId, PatternId, Primitive, TextPart, UnaryOperator,
};
use asterion_span::{ItemId, UnorderedMap};

use crate::warnings::outside::found::{Asked, Found, Known as Program};
use crate::warnings::outside::possible::{
    Condition, Facts, Known, NumberId, Numbers, Operation, Seen, Values,
};
use crate::warnings::outside::taint::{Doubt, Origins, Root, Size, Step, Taint};

/// The code of one function and what the checker found out about it.
#[derive(Clone, Copy)]
pub(crate) struct Code<'code> {
    pub(crate) item: ItemId,
    pub(crate) body: &'code Body,
    pub(crate) checked: &'code Checked,
    /// Whether it is code of the program itself.
    pub(crate) is_own: bool,
}

/// Whether the walk is in the code of the function, or in a closure inside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Body,
    Closures,
}

/// A closure that is walked after the code around it: nobody knows when it runs.
struct Waiting {
    closure: ExprId,
    /// The value of its first parameter, if a function of the standard library gives one.
    first: Taint,
    /// What is known where the closure is made.
    facts: Facts,
    /// How many comparisons there were before it.
    before: usize,
}

/// What a comparison says about a number where it holds, or where it does not.
pub(super) struct Learned {
    pub(super) number: NumberId,
    pub(super) known: Known,
}

/// A variable that got another value, with the one before.
pub(super) struct Change {
    pub(super) local: LocalId,
    pub(super) before: Taint,
}

/// A place where the function ends without a failure.
pub(super) struct Exit {
    pub(super) value: Taint,
    pub(super) facts: Facts,
}

/// The walk over one function.
pub(crate) struct Walk<'code, 'program> {
    pub(super) code: Code<'code>,
    pub(super) known: &'code Program<'program>,
    pub(super) origins: Origins,
    pub(super) values: Values,
    /// What is known at the place where the walk is.
    pub(super) facts: Facts,
    /// What every comparison so far says about a number, wherever it was.
    pub(super) learned: Vec<Learned>,
    /// Those of them that come after the closure that is walked, and outside of it.
    pub(super) later: Range<usize>,
    pub(super) locals: UnorderedMap<LocalId, Taint>,
    /// The variables that got another value, with the one before, in this order.
    pub(super) changes: Vec<Change>,
    waiting: Vec<Waiting>,
    phase: Phase,
    /// The operation whose clause the walk is in.
    pub(super) clause: Option<Asked>,
    /// Whether the value of that clause is the answer.
    pub(super) is_answering: bool,
    /// What the clauses of the `handle` around the walk give with `stop`.
    pub(super) stopped: Taint,
    pub(super) exits: Vec<Exit>,
    /// What is known where a `break` leaves each loop around the walk, the innermost last.
    pub(super) breaks: Vec<Facts>,
    pub(super) found: Found,
}

impl<'code, 'program> Walk<'code, 'program> {
    pub(crate) fn new(code: Code<'code>, known: &'code Program<'program>) -> Self {
        Self {
            code,
            known,
            origins: Origins::default(),
            values: Values::default(),
            facts: Facts::default(),
            learned: Vec::new(),
            later: 0..0,
            locals: UnorderedMap::default(),
            changes: Vec::new(),
            waiting: Vec::new(),
            phase: Phase::Body,
            clause: None,
            is_answering: false,
            stopped: Taint::default(),
            exits: Vec::new(),
            breaks: Vec::new(),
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
        self.leave(value);
        self.summarize();
        self.phase = Phase::Closures;
        let mut next = 0;
        while let Some(waiting) = self.waiting.get_mut(next) {
            let facts = mem::take(&mut waiting.facts);
            let (closure, first) = (waiting.closure, waiting.first.clone());
            self.later = waiting.before..self.learned.len();
            self.closure(closure, &first, facts);
            next = next.saturating_add(1);
        }
        self.found
    }

    pub(super) fn closure(&mut self, id: ExprId, first: &Taint, facts: Facts) {
        let Expr::Closure(closure) = &self.code.body.expressions[id].content else {
            return;
        };
        self.facts = facts;
        let clean = Taint::default();
        for (position, parameter) in closure.parameters.iter().enumerate() {
            let taint = if position == 0 { first } else { &clean };
            self.bind(parameter.pattern, taint);
        }
        self.expr(closure.value);
    }

    /// Walks a closure later, with `first` as the value of its first parameter.
    pub(super) fn wait(&mut self, closure: ExprId, first: Taint) {
        self.waiting.push(Waiting {
            closure,
            first,
            facts: self.facts.clone(),
            before: self.learned.len(),
        });
    }

    /// The function ends here with this value.
    pub(super) fn leave(&mut self, value: Taint) {
        let facts = mem::replace(&mut self.facts, Facts::ended());
        if self.phase == Phase::Body && !facts.is_ended() {
            self.exits.push(Exit { value, facts });
        }
    }

    /// What is known where the walk is.
    pub(super) fn seen(&self) -> Seen<'_> {
        Seen {
            facts: &self.facts,
            origins: &self.origins,
            unknown_from: Doubt::Numbers,
        }
    }

    pub(super) fn expr(&mut self, id: ExprId) -> Taint {
        let taint = self.walked(id);
        if let Some(number) = self.values.either(&taint.numbers) {
            return taint.with_number(number);
        }
        if taint.is_clean() {
            return taint;
        }
        match self.numbers_of(self.code.checked.expressions.get(&id).copied()) {
            Some(of_type) => self.with_number(taint, of_type),
            None => taint,
        }
    }

    /// A whole number from outside with its identity.
    pub(super) fn with_number(&mut self, taint: Taint, of_type: Numbers) -> Taint {
        let number = self.values.read(taint.whole().origins().to_vec(), of_type);
        taint.with_number(number)
    }

    pub(super) fn walked(&mut self, id: ExprId) -> Taint {
        match &self.code.body.expressions[id].content {
            Expr::Error(_)
            | Expr::Function(_)
            | Expr::Operation { .. }
            | Expr::FunctionOf { .. }
            | Expr::Resume
            // It has no value of the program in it.
            | Expr::NamedField(_) => Taint::default(),
            Expr::Literal(_) | Expr::Const(_) | Expr::Constructor(_) => self.written(id),
            Expr::Text(_)
            | Expr::Display(_)
            | Expr::Template { .. }
            | Expr::Embedded(_)
            | Expr::List { .. } => self.made(id),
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
            | Expr::While { .. }
            | Expr::WhileLet { .. }
            | Expr::Match { .. }
            | Expr::Handle { .. }
            | Expr::For { .. }
            | Expr::Return(_)
            | Expr::Stop(_)
            | Expr::Break
            | Expr::Continue => self.control(id),
            Expr::Binary { .. }
            | Expr::Unary { .. }
            | Expr::Index { .. }
            | Expr::Assign { .. }
            | Expr::Current(_)
            | Expr::Call { .. }
            | Expr::MethodCall { .. } => {
                let taint = self.operation(id);
                if matches!(self.ty(id), Some(Ty::Primitive(Primitive::Never))) {
                    self.facts.end();
                }
                taint
            }
        }
    }

    /// Values that are written in the code.
    pub(super) fn written(&mut self, id: ExprId) -> Taint {
        let content = &self.code.body.expressions[id].content;
        if let Expr::Literal(Literal::Integer { value, .. }) = content {
            let number = self.values.fixed(Numbers::one(i128::from(*value)));
            return Taint::number(number);
        }
        if let Expr::Literal(Literal::Bool(is_true)) = content {
            let always = Condition::always();
            return Taint::condition(if *is_true { always } else { always.flipped() });
        }
        if let Expr::Const(item) = content
            && let Some(value) = self.known.constants.get(item)
        {
            return Taint::number(self.values.fixed(Numbers::one(*value)));
        }
        // `None`, which has no number in it.
        if let Expr::Constructor(constructor) = content
            && self.is_wrapper(id)
        {
            let condition = self.created(constructor);
            return Taint::number(self.values.fixed(Numbers::none())).with_condition(condition);
        }
        Taint::default()
    }

    /// Variables, and values that are built from others or taken from them.
    pub(super) fn value(&mut self, id: ExprId) -> Taint {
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
            // The function ends here if the value is an `Err`.
            let mut value = self.expr(*value);
            let facts = mem::take(&mut self.facts);
            self.facts = facts.and(&value.known().yes);
            value.condition = None;
            return value;
        }
        if let Expr::Block { statements, value } = content {
            return self.block(statements, *value);
        }
        // A closure runs later, if at all.
        self.wait(id, Taint::default());
        Taint::default()
    }

    /// Operators, positions, changes, and calls.
    pub(super) fn operation(&mut self, id: ExprId) -> Taint {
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
                UnaryOperator::Negate => {
                    let zero = Taint::number(self.values.fixed(Numbers::one(0)));
                    self.calculated(Operation::Subtract, [&zero, &operand], id)
                }
                UnaryOperator::Not => Taint::condition(operand.known().flipped()),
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
    pub(super) fn made(&mut self, id: ExprId) -> Taint {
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
        let mut made = Taint::default();
        if let Expr::List { elements, rest } = content {
            parts.extend(elements.iter().chain(rest));
            if rest.is_none() && self.is_array(id) {
                made.size = Size::Elements(elements.len());
            }
        }
        for part in parts {
            self.expr(part);
        }
        made
    }

    /// Gives a variable that is there already another value.
    pub(super) fn change(&mut self, local: LocalId, value: Taint) {
        let before = self.locals.insert(local, value);
        self.changes.push(Change {
            local,
            before: before.unwrap_or_default(),
        });
    }

    pub(super) fn ty(&self, id: ExprId) -> Option<&Ty> {
        let checked = self.code.checked;
        checked
            .expressions
            .get(&id)
            .map(|ty| checked.types.get(*ty))
    }

    /// The numbers that a value of this type can be, if it is a whole number, or has one in a `Result`
    /// or an `Option`.
    pub(super) fn numbers_of(&self, ty: Option<TyId>) -> Option<Numbers> {
        let ty = self.code.checked.types.get(ty?);
        if let Ty::Named(item, arguments) = ty
            && self.known.wrappers.contains(item)
        {
            return self.numbers_of(arguments.first().copied());
        }
        let Ty::Primitive(primitive) = ty else {
            return None;
        };
        let range = primitive.integer_range()?;
        Some(Numbers::between(*range.start(), *range.end()))
    }

    /// The same for the value that a pattern is compared with.
    pub(super) fn numbers_of_pattern(&self, pattern: PatternId) -> Option<Numbers> {
        self.numbers_of(self.code.checked.patterns.get(&pattern).copied())
    }

    /// Whether the value is a `Result` or an `Option`.
    pub(super) fn is_wrapper(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Named(item, _)) if self.known.wrappers.contains(item))
    }

    pub(super) fn is_whole_number(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Primitive(primitive)) if primitive.integer_range().is_some())
    }

    pub(super) fn is_array(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Array(_)))
    }

    pub(super) fn is_bool(&self, id: ExprId) -> bool {
        matches!(self.ty(id), Some(Ty::Primitive(Primitive::Bool)))
    }
}

/// The step to the element of a tuple at `position`.
pub(super) fn element_step(position: usize) -> Step {
    Step::Element(u32::try_from(position).unwrap_or(u32::MAX))
}
