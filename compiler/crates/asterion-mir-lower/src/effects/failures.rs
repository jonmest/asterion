//! The handlers of the system for failures that the program does not catch. Their clause stops the
//! code with the stop signal [`FAILED`] and the text of the failure, which the runtime library
//! writes: the text of `Display` for `main` (PRG-05), and the value as it is shown for a test
//! (MOD-23).

use asterion_abi::FAILED;
use asterion_core::{Body, Failure, Ty, Used};

use crate::code::function::Lowering;
use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::types;
use asterion_mir::{
    Class, Convention, Function, FunctionId, Statement, Static, StaticField, StaticId,
};
use asterion_mir::{LocalId, Value};

/// How the failures of an entry are written.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Written<'core> {
    /// With the functions that `main` names for them.
    Main(&'core [Failure]),
    /// As their values are shown, for a test.
    Test,
}

impl Lowering<'_, '_> {
    /// The call that gives the text of the failure `value`. `used` has no effects: it is `display` of
    /// the type, or that of the evidence if an implementation is derived (MOD-17).
    fn failure_text(&mut self, used: &Used, value: LocalId) -> Lowered<Value> {
        if used.member.is_some() {
            let (_, position) = self.context.member(used.function)?;
            let position = u32::try_from(position).map_err(|_| Problem::Broken("many members"))?;
            let hidden = self.member_hidden(used)?;
            let evidence = *hidden.first().ok_or(Problem::Broken("no evidence"))?;
            let member = Value::Field(evidence, position);
            let member = self.local_value("member", Class::Object, member)?;
            let empty = self.context.empty_variant(0)?;
            let mut all = vec![self.empty_handlers(empty)?];
            all.extend(hidden);
            all.push(value);
            return Ok(Value::CallClosure(member, all));
        }
        let code = self.context.code(used.function);
        let code = code.ok_or(Problem::NotYet(Feature::ForeignCode))?;
        if !types::effects_of(&code.body.effects)?.is_empty() {
            return Err(Problem::NotYet(Feature::Program));
        }
        let mut all = self.hidden_arguments(used, &code.type_parameters)?;
        all.push(value);
        Ok(Value::Call(self.context.function(used.function)?, all))
    }
}

impl<'core> Context<'core> {
    /// The handler of the system for a failure, in the entry of `body`.
    pub(crate) fn system_failure(
        &mut self,
        effect: &Ty,
        body: &'core Body,
        written: Written<'core>,
    ) -> Lowered<StaticId> {
        let Ty::Effect { arguments, .. } = effect else {
            return Err(Problem::Broken("a failure that is not an effect"));
        };
        let error = arguments
            .first()
            .ok_or(Problem::Broken("a failure without a type"))?;
        let clause = self.failure_writer(effect, error, body, written)?;
        let closure = self.static_closure(clause)?;
        self.add_static(Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag: 0,
            fields: vec![StaticField::Static(closure)],
        })
    }

    /// The clause of `raise`: it turns the error into text, and stops with [`FAILED`].
    fn failure_writer(
        &mut self,
        effect: &Ty,
        error: &Ty,
        body: &'core Body,
        written: Written<'core>,
    ) -> Lowered<FunctionId> {
        let id = self.reserve()?;
        let mut lowering = Lowering::new(self, body);
        let closure = lowering.local("closure", Class::Object)?;
        let handlers = lowering.local("handlers", Class::Number)?;
        let value = lowering.local_of("error", error)?;
        let call = match written {
            Written::Main(failures) => {
                let failure = failures.iter().find(|failure| failure.effect == *effect);
                let failure = failure.ok_or(Problem::Broken("a failure of main without text"))?;
                lowering.failure_text(&failure.text, value)?
            }
            Written::Test => Value::Call(lowering.context.show(error)?, vec![value]),
        };
        let text = lowering.local_value("text", Class::Object, call)?;
        let signal = lowering.local_value("signal", Class::Number, Value::Number(FAILED))?;
        lowering.emit(Statement::Unwind {
            value: text,
            signal,
        });
        let (code, locals) = lowering.finish();
        self.define(
            id,
            Function {
                name: format!("{effect}.raise of the system"),
                convention: Convention::Code,
                parameters: vec![closure, handlers, value],
                locals,
                body: code,
            },
        )?;
        Ok(id)
    }
}
