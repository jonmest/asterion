//! Lowers `with_system`, with which a test of the library itself gets effects of the system (PRG-224).

use asterion_abi::{Kind, RuntimeFunction};
use asterion_core::{Effects, ExprId, Ty};
use asterion_mir::{Class, Static, StaticField, Value};
use asterion_spec::library::names;

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

impl Lowering<'_, '_> {
    /// `with_system(body)`: runs the closure with the handlers of the system for `Async`, `Clock`, and
    /// `Postgres`, as `main` has them, besides those of the call.
    pub(super) fn with_system(
        &mut self,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let [body] = arguments else {
            return Err(Problem::Broken("`with_system` without one argument"));
        };
        let body = self.expression(*body)?;
        let Ty::Function {
            result,
            effects: row,
            ..
        } = &body.ty
        else {
            return Err(Problem::Broken(
                "`with_system` of something that is not a function",
            ));
        };
        let mut fields = Vec::new();
        for known in [names::ASYNC, names::CLOCK, names::POSTGRES] {
            let all = types::effects_of(row)?;
            let of_name =
                |effect: &&Ty| matches!(effect, Ty::Effect { name, .. } if name == known.name);
            let effect = all.iter().find(of_name);
            let effect = effect.ok_or(Problem::Broken("a body without an effect of the system"))?;
            fields.push(StaticField::Static(self.context.effect_key(effect)?));
            let handler = self.context.handler_of_system(effect)?;
            fields.push(StaticField::Static(handler));
        }
        let added = self.context.add_static(Static::Object {
            kind: Kind::Fields,
            tag: 0,
            fields,
        })?;
        let added = self.local_value("added", Class::Number, Value::Static(added))?;
        let handlers = self.handlers_or_zero(effects)?;
        let result = (**result).clone();
        let arguments = vec![body.local, handlers, added];
        self.waits(RuntimeFunction::WithSystem, arguments, result)
    }
}
