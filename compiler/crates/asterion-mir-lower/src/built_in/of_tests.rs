//! Lowers `with_system`, with which a test of the library itself gets effects of the system (PRG-224).

use asterion_abi::{Kind, RuntimeFunction};
use asterion_core::{Effects, ExprId, Ty};
use asterion_mir::{Class, Static, StaticField, Value};
use asterion_spec::library::{Known, names};

use crate::code::function::{Lowering, Valued};
use crate::problem::{Lowered, Problem};
use crate::types;

/// What a test of the library can get from the system.
const GIVEN: [Known; 5] = [
    names::ASYNC,
    names::CLOCK,
    names::ENV,
    names::POSTGRES,
    names::TCP,
];

impl Lowering<'_, '_> {
    /// `with_system(body)`: runs the closure with handlers of the system, as `main` has them, besides those of the
    /// call: for each of these effects that the module of the library names there.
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
        // Those of the code around the call are not in it, because they are a parameter of the function.
        let all = types::effects_of(row)?;
        for known in GIVEN {
            let of_name =
                |effect: &&Ty| matches!(effect, Ty::Effect { name, .. } if name == known.name);
            let Some(effect) = all.iter().find(of_name) else {
                continue;
            };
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
        let arguments = vec![body.local()?, handlers, added];
        self.waits(RuntimeFunction::WithSystem, arguments, result)
    }
}
