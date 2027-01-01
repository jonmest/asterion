//! Lowers calls, functions as values, closures, and operations of effects. Evidence is in
//! `evidence`.
//!
//! A function of the program gets, in this order: a word with a bit for each type parameter that
//! says whether it stands for objects (if it has type parameters), the text of each type parameter
//! that the keys of its handlers need (see `effects/keys/texts.rs`), the evidence for its needs, the
//! handlers of its effects (if it has effects), the handlers that it gets as arguments of their own
//! (`effects/direct.rs`), and its own parameters. A closure, and every
//! function as a value, gets itself, then handlers (zero if it has no effects), then its
//! parameters.

use asterion_core::{Effects, ExprId, Ty, Used};
use asterion_mir::Taken;
use asterion_span::ItemId;

use crate::code::function::{Lowering, Valued};
use crate::effects::{self, Marked};
use crate::evidence::members;
use crate::problem::{Feature, Lowered, Problem};
use crate::type_words::layout::Layout;
use crate::type_words::shapes;
use crate::types::{self};
use asterion_mir::LocalId;
use asterion_mir::Value;

impl Lowering<'_, '_> {
    /// `f(a, b)`
    pub(crate) fn call(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        if used.member.is_some() {
            return self.call_member(used, arguments, effects);
        }
        let Some(code) = self.context.code(used.function) else {
            return Err(Problem::NotYet(Feature::ForeignCode));
        };
        let mut all = self.hidden_arguments(used, &code.type_parameters)?;
        let has_effects = !types::effects_of(&code.body.effects)?.is_empty();
        if has_effects {
            let marks = self.marks_for(used, &code.type_parameters, &code.body.effects)?;
            all.push(self.handlers_with(effects, marks)?);
            all.extend(self.handler_arguments(effects, used)?);
        }
        let mut flat = None;
        for argument in arguments {
            let value = self.expression(*argument)?;
            if flat.is_none() {
                flat = self.flat_words(&value.ty)?;
            }
            all.extend(value.locals());
        }
        let function = self.called_function(used, &code.type_parameters)?;
        let ty = self.result_type(used)?;
        let result_key = self.flat_words(&ty)?;
        if flat.is_none() {
            flat.clone_from(&result_key);
        }
        if flat.is_some()
            && self.context.can_specialize(used.function)
            && self.shape_of_call(used, &code.type_parameters)?.is_none()
        {
            let key = flat.ok_or(Problem::Broken("a flat call with no key"))?;
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let local = self.local_of("called", &ty)?;
        self.emit(asterion_mir::Statement::Let(
            local,
            Value::Call(function, all, Taken::NOTHING),
        ));
        if has_effects {
            self.check_stop()?;
        }
        let called = match result_key {
            Some(key) => {
                let second = self.local_of("called", &ty)?;
                self.emit(asterion_mir::Statement::Let(
                    second,
                    Value::Further(local, 0),
                ));
                Valued::flat(local, second, key, ty)
            }
            None => Valued::one(local, ty),
        };
        self.came_back(called)
    }

    /// The MIR function that a direct call goes to: a copy for the shape of its type parameters
    /// when the call knows their classes, or the one function for all shapes.
    fn called_function(
        &mut self,
        used: &Used,
        names: &[String],
    ) -> Lowered<asterion_mir::FunctionId> {
        if used.member.is_none() && self.context.can_specialize(used.function) {
            let shape = self.shape_of_call(used, names)?;
            if let Some(shape) = shape {
                return self.context.specialized(used.function, shape);
            }
        }
        self.context.function(used.function)
    }

    /// The shape of the type parameters of a call, if the call knows all of their classes.
    fn shape_of_call(&self, used: &Used, names: &[String]) -> Lowered<Option<Box<[Layout]>>> {
        if used.types.len() != names.len() {
            return Ok(None);
        }
        let mut layouts = Vec::new();
        for ty in &used.types {
            layouts.push(self.context.layout_of(ty, &self.scope)?);
        }
        Ok(shapes::key_of(&layouts))
    }

    /// `x.f()` where `x` is of a type parameter: the function comes from the evidence.
    fn call_member(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let (_, position) = self.context.member(used.function)?;
        let hidden = self.member_hidden(used)?;
        let evidence = *hidden.first().ok_or(Problem::Broken("no evidence"))?;
        let position = u32::try_from(position).map_err(|_| Problem::Broken("many members"))?;
        let member = if let Some(local) = self.member_closure(evidence, position)? {
            local
        } else {
            let field = Value::Field(evidence, position);
            self.assign("member", Ty::Unit, field)?.local()?
        };
        members::mark_member(self, member, used.function)?;
        let (declared, _) = self.context.member(used.function)?;
        let wanted = declared
            .functions
            .iter()
            .find(|wanted| wanted.id == used.function);
        let wanted = wanted.ok_or(Problem::Broken("a function of a trait that does not exist"))?;
        let marks = self.marks_for(used, &wanted.type_parameters, &wanted.effects)?;
        let mut all = vec![self.handlers_with(effects, marks)?];
        all.extend(self.handler_arguments(effects, used)?);
        all.extend(hidden);
        for argument in arguments {
            let value = self.expression(*argument)?;
            if let Some(key) = self.flat_words(&value.ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
            all.push(self.one(&value)?);
        }
        let ty = self.result_type(used)?;
        if let Some(key) = self.flat_words(&ty)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let called = self.assign("called", ty, Value::CallClosure(member, all))?;
        self.check_stop_of(effects)?;
        self.came_back(called)
    }

    /// `f(a)` where `f` is a value.
    pub(crate) fn apply(
        &mut self,
        function: ExprId,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let function = self.expression(function)?;
        let Ty::Function { result, .. } = &function.ty else {
            return Err(Problem::Broken("a call of a value that is not a function"));
        };
        let ty = (**result).clone();
        if let Some(key) = self.flat_words(&ty)? {
            return Err(Problem::DisabledFlat(Box::new(key)));
        }
        let mut all = vec![self.handlers_or_zero(effects)?];
        for argument in arguments {
            let value = self.expression(*argument)?;
            if let Some(key) = self.flat_words(&value.ty)? {
                return Err(Problem::DisabledFlat(Box::new(key)));
            }
            all.push(self.one(&value)?);
        }
        let called = self.assign("called", ty, Value::CallClosure(function.local()?, all))?;
        self.check_stop_of(effects)?;
        self.came_back(called)
    }

    /// The type of the result of a call.
    pub(super) fn result_type(&self, used: &Used) -> Lowered<Ty> {
        let signature = self.context.signature(used.function)?;
        self.called_type(&signature.result, used)
    }

    /// The arguments for the type parameters and the needs of a called function.
    pub(crate) fn hidden_arguments(
        &mut self,
        used: &Used,
        names: &[String],
    ) -> Lowered<Vec<LocalId>> {
        let mut hidden = Vec::new();
        if !names.is_empty() {
            let mut bits = Vec::new();
            for ty in &used.types {
                bits.push(self.context.type_bit(ty, &self.scope)?);
            }
            hidden.push(
                self.assign("types", Ty::Unit, Value::Types(bits))?
                    .local()?,
            );
        }
        for position in self.context.type_texts.of(used.function).to_vec() {
            let argument = self.type_argument((used.function, names), used, position)?;
            hidden.push(argument);
        }
        for position in self.context.type_texts.rows_of(used.function).to_vec() {
            let ty = used.types.get(position);
            let ty = ty.ok_or(Problem::Broken("a type argument is missing"))?;
            hidden.push(self.type_text(ty)?);
        }
        for evidence in &used.evidence {
            hidden.push(self.evidence(evidence)?);
        }
        Ok(hidden)
    }

    /// The text that a call of the function `called` with type parameters `names` passes for the
    /// type parameter at `position`: the text of a type, or the mark of a row variable.
    pub(crate) fn type_argument(
        &mut self,
        called: (ItemId, &[String]),
        used: &Used,
        position: usize,
    ) -> Lowered<LocalId> {
        let (function, names) = called;
        let ty = used.types.get(position);
        let ty = ty.ok_or(Problem::Broken("a type argument is missing"))?;
        let Ty::Row(_) = ty else {
            return self.type_text(ty);
        };
        let name = names.get(position);
        let name = name.ok_or(Problem::Broken("a type parameter is missing"))?;
        let texts = self.scope.texts.clone();
        effects::mark_argument(self, &texts, (function, name), ty)
    }

    /// A local with the text of a type, for the key of a handler.
    pub(crate) fn type_text(&mut self, ty: &Ty) -> Lowered<LocalId> {
        let scope = self.scope.clone();
        effects::text_of(self, ty, &scope)
    }

    /// The handlers for a call of a closure.
    pub(crate) fn handlers_or_zero(&mut self, effects: &Effects) -> Lowered<LocalId> {
        self.handlers_with(effects, Vec::new())
    }

    /// The handlers for a call. A row variable of the function can stand for no effects at all:
    /// then it gets an object without handlers.
    pub(crate) fn handlers_with(
        &mut self,
        effects: &Effects,
        marks: Vec<Marked>,
    ) -> Lowered<LocalId> {
        if types::effects_of(&effects.row)?.is_empty() && marks.is_empty() {
            let empty = self.context.empty_variant(0)?;
            return self.empty_handlers(empty);
        }
        self.handlers_for(effects, marks)
    }

    /// Checks the stop signal of a call of a closure, if it has effects.
    pub(crate) fn check_stop_of(&mut self, effects: &Effects) -> Lowered<()> {
        if types::effects_of(&effects.row)?.is_empty() {
            return Ok(());
        }
        self.check_stop()
    }
}
