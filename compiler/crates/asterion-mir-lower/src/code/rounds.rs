//! Lowers the whole code of a function. If the function ends by calling itself, that call starts
//! the next round of a loop around the code instead, so that it needs no stack (EXP-30).
//!
//! What a round gets is in locals outside of the loop, which such a call sets. A round first copies
//! them, because a closure keeps the values of its own round, and because all arguments are
//! computed from the values before the call. To every step after this one, that is an ordinary loop
//! with variables that change.
//!
//! A call that passes other types than those that the function got also changes what says which
//! values are objects. Then an object holds everything that a round gets, and each such call makes
//! a new one: the object knows which of its fields are objects.

use std::mem;

use asterion_core::{Body, Effects, Expr, ExprId, Function as CoreFunction, Ty, Used};

use crate::code::function::{Lowering, ValueWords, Valued};
use crate::effects;
use crate::evidence::chosen;
use crate::problem::{Lowered, Problem};
use crate::type_words::layout::Layout;
use crate::types::{self, Names, TypeScope, TypeText};
use asterion_mir::Value;
use asterion_mir::{Class, LabelId, LocalId, Statement};

/// The loop around the code of a function that ends by calling itself.
#[derive(Debug)]
pub(crate) struct Rounds {
    /// Its label.
    label: LabelId,
    /// The calls that start the next round.
    calls: Vec<ExprId>,
    /// What such a call changes.
    next: Next,
}

/// Where a round finds what it gets.
#[derive(Debug, Clone)]
enum Next {
    /// In locals for each parameter that changes. All others stay as they are.
    Locals(Vec<Option<ValueWords>>),
    /// In the fields of the object in this local.
    Object { object: LocalId, passed: Passed },
}

/// What the calls that start the next round pass besides the values of the parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Passed {
    /// The types that the function got, so the evidence and handlers stay the same as well.
    SameTypes,
    /// Other types, but the same row variables, so that the handlers stay the same.
    OtherTypes,
    /// Other types and handlers.
    OtherHandlers,
}

/// What a function gets, in the order of its parameters.
#[derive(Debug, Default)]
pub(crate) struct Inputs {
    /// The object with all of it, in a round that gets one.
    object: Option<LocalId>,
    /// The locals with what was read so far, which are the parameters if there is no object.
    pub(crate) all: Vec<LocalId>,
}

/// Lowers the code of a function, and gives back its parameters.
pub(crate) fn lower_code(
    lowering: &mut Lowering<'_, '_>,
    function: &CoreFunction,
) -> Lowered<Vec<LocalId>> {
    let mut inputs = Inputs::default();
    lowering.own.wanted = lowering.context.direct.of(function.id).to_vec();
    lowering.hidden_inputs(function, &mut inputs)?;
    let calls = function.body.tail_calls(function.id);
    if calls.is_empty() {
        lowering.lower_once(&mut inputs)?;
        return Ok(inputs.all);
    }
    match passed(function, &calls)? {
        Passed::SameTypes => lowering.repeat_with_locals(calls, &mut inputs)?,
        passed @ (Passed::OtherTypes | Passed::OtherHandlers) => {
            lowering.repeat_with_object(function, calls, passed, &mut inputs)?;
        }
    }
    Ok(inputs.all)
}

/// What the calls that start the next round of a function pass besides values.
fn passed(function: &CoreFunction, calls: &[ExprId]) -> Lowered<Passed> {
    let row = types::effects_of(&function.body.effects)?;
    let mut passed = Passed::SameTypes;
    for call in calls {
        let Expr::Call { used, .. } = &function.body.expressions[*call] else {
            return Err(Problem::Broken("a call that is not one"));
        };
        for (name, ty) in function.type_parameters.iter().zip(&used.types) {
            let own = Ty::Parameter(name.clone());
            // A row variable is passed on as a row with nothing else in it.
            if *ty == own || *ty == Ty::Row(Box::new([own.clone()])) {
                continue;
            }
            if row.contains(&own) {
                return Ok(Passed::OtherHandlers);
            }
            passed = Passed::OtherTypes;
        }
    }
    Ok(passed)
}

/// Whether one of the calls gives the parameter at `position` another value than it has.
fn is_changed(body: &Body, calls: &[ExprId], position: usize) -> bool {
    let Some(parameter) = body.parameters.get(position) else {
        return true;
    };
    calls.iter().any(|call| {
        let Expr::Call { arguments, .. } = &body.expressions[*call] else {
            return true;
        };
        let argument = arguments.get(position).map(|id| &body.expressions[*id]);
        argument != Some(&Expr::Variable(*parameter))
    })
}

impl Lowering<'_, '_> {
    /// Lowers code that no loop is around.
    pub(crate) fn lower_once(&mut self, inputs: &mut Inputs) -> Lowered<()> {
        self.handlers_input(inputs, Class::Number)?;
        let parameters = self.parameter_inputs(inputs)?;
        self.lower_round(&parameters)
    }

    /// Lowers the code from its parameters on, which are in these locals.
    fn lower_round(&mut self, parameters: &[ValueWords]) -> Lowered<()> {
        for (variable, local) in self.body.parameters.iter().zip(parameters) {
            self.bind_parameter(*variable, local.clone())?;
        }
        self.setup_handlers_done();
        self.lower_result()
    }

    fn lower_result(&mut self) -> Lowered<()> {
        let result = self.expression(self.body.value)?;
        if self.gives.is_none() {
            self.gives = Some(result.ty.clone());
        }
        self.emit_return(&result)?;
        Ok(())
    }

    /// Lowers code whose rounds all get the same types, evidence, and handlers.
    fn repeat_with_locals(&mut self, calls: Vec<ExprId>, inputs: &mut Inputs) -> Lowered<()> {
        let body = self.body;
        self.handlers_input(inputs, Class::Number)?;
        let parameters = self.parameter_inputs(inputs)?;
        let mut next = Vec::new();
        for (position, (variable, local)) in body.parameters.iter().zip(parameters).enumerate() {
            let declared = &body.variables[*variable];
            if !declared.is_mutable && !is_changed(body, &calls, position) {
                self.bind_words(*variable, local);
                next.push(None);
                continue;
            }
            let value = self.valued_from_words(declared.ty.clone(), &local.locals())?;
            let own = self.copy_value(&declared.name, &value)?;
            next.push(Some(own.words));
        }
        self.setup_handlers_done();
        let locals = next.clone();
        self.repeat(calls, Next::Locals(next), |this| {
            for (variable, local) in body.parameters.iter().zip(locals) {
                let Some(local) = local else { continue };
                let declared = &body.variables[*variable];
                let value = this.valued_from_words(declared.ty.clone(), &local.locals())?;
                if !declared.is_mutable {
                    let round = this.copy_value(&declared.name, &value)?;
                    this.bind_words(*variable, round.words);
                } else if this.is_cell(*variable) {
                    this.bind_parameter(*variable, local)?;
                } else {
                    this.bind_words(*variable, local);
                }
            }
            this.lower_result()
        })
    }

    /// Lowers code whose rounds can get other types, with an object for what each round gets.
    fn repeat_with_object(
        &mut self,
        function: &CoreFunction,
        calls: Vec<ExprId>,
        passed: Passed,
        inputs: &mut Inputs,
    ) -> Lowered<()> {
        let mut fields = inputs.all.clone();
        if passed == Passed::OtherHandlers {
            fields.push(self.input(inputs, "handlers", Class::Number)?);
            self.own_handler_inputs(inputs)?;
        } else {
            self.handlers_input(inputs, Class::Number)?;
        }
        let parameters = self.parameter_inputs(inputs)?;
        for parameter in &parameters {
            fields.extend(parameter.locals());
        }
        let object = Value::New { tag: 0, fields };
        let object = self.local_value("round", Class::Object, object)?;
        self.repeat(calls, Next::Object { object, passed }, |this| {
            let mut inputs = Inputs {
                object: Some(object),
                all: Vec::new(),
            };
            this.hidden_inputs(function, &mut inputs)?;
            if passed == Passed::OtherHandlers {
                // The round before made them, and only the object keeps them.
                this.handlers_input(&mut inputs, Class::Object)?;
            }
            let parameters = this.parameter_inputs(&mut inputs)?;
            this.lower_round(&parameters)?;
            this.place_prologue();
            Ok(())
        })
    }

    /// Adds a loop around the code that `lower` lowers.
    fn repeat(
        &mut self,
        calls: Vec<ExprId>,
        next: Next,
        lower: impl FnOnce(&mut Self) -> Lowered<()>,
    ) -> Lowered<()> {
        let label = self.label();
        self.rounds = Some(Rounds { label, calls, next });
        let (block, ()) = self.block(lower)?;
        self.emit(Statement::Loop(label, block));
        Ok(())
    }

    /// Whether an expression is a call that starts the next round.
    pub(crate) fn ends_round(&self, id: ExprId) -> bool {
        let rounds = self.rounds.as_ref();
        rounds.is_some_and(|rounds| rounds.calls.contains(&id))
    }

    /// Lowers a call that starts the next round: all that it passes is computed before anything
    /// changes.
    pub(crate) fn start_round(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
    ) -> Lowered<Valued> {
        let rounds = self.rounds.as_ref();
        let rounds = rounds.ok_or(Problem::Broken("a round of code that has none"))?;
        let (label, next) = (rounds.label, rounds.next.clone());
        match next {
            Next::Locals(locals) => {
                let mut values = Vec::new();
                for argument in arguments {
                    values.push(self.expression(*argument)?);
                }
                for (local, value) in locals.into_iter().zip(values) {
                    // An argument that never has a value ends the way before this.
                    let Some(local) = local.filter(|_| value.ty != Ty::Never) else {
                        continue;
                    };
                    let targets = local.locals();
                    let sources = value.locals();
                    if targets.len() != sources.len() {
                        return Err(Problem::Broken("a round with another number of words"));
                    }
                    for (target, source) in targets.into_iter().zip(sources) {
                        self.emit(Statement::Set(target, source));
                    }
                }
            }
            Next::Object { object, passed } => {
                let code = self.context.code(used.function);
                let code = code.ok_or(Problem::Broken("a function without code"))?;
                let mut fields = self.hidden_arguments(used, &code.type_parameters)?;
                if passed == Passed::OtherHandlers {
                    let marks = self.marks_for(used, &code.type_parameters, &code.body.effects)?;
                    fields.push(self.handlers_with(effects, marks)?);
                }
                for argument in arguments {
                    let value = self.expression(*argument)?;
                    fields.extend(value.locals());
                }
                let value = Value::New { tag: 0, fields };
                let value = self.local_value("round", Class::Object, value)?;
                self.emit(Statement::Set(object, value));
            }
        }
        self.emit(Statement::Continue(label));
        self.never()
    }

    /// The next thing that the function gets.
    fn input(&mut self, inputs: &mut Inputs, name: &str, class: Class) -> Lowered<LocalId> {
        let local = if let Some(object) = inputs.object {
            let position = u32::try_from(inputs.all.len());
            let position = position.map_err(|_| Problem::Broken("many parameters"))?;
            self.local_value(name, class, Value::Field(object, position))?
        } else {
            self.local(name, class)?
        };
        inputs.all.push(local);
        Ok(local)
    }

    /// The handlers of the effects of the function, if it has any.
    fn handlers_input(&mut self, inputs: &mut Inputs, class: Class) -> Lowered<()> {
        let body = self.body;
        if types::effects_of(&body.effects)?.is_empty() {
            return Ok(());
        }
        let handlers = self.input(inputs, "handlers", class)?;
        self.handlers = Some(handlers);
        self.own_handler_inputs(inputs)?;
        self.start_row(&body.effects)
    }

    /// The handlers that the function gets as parameters of their own. All rounds have the same.
    fn own_handler_inputs(&mut self, inputs: &mut Inputs) -> Lowered<()> {
        for effect in mem::take(&mut self.own.wanted) {
            let own = effects::borrowed(self, &effect)?;
            inputs.all.push(own.local);
            self.own.add(own);
        }
        Ok(())
    }

    /// The parameters that the function has in the code.
    fn parameter_inputs(&mut self, inputs: &mut Inputs) -> Lowered<Vec<ValueWords>> {
        let body = self.body;
        let mut locals = Vec::new();
        for parameter in &body.parameters {
            let declared = &body.variables[*parameter];
            let layout = self.context.layout_of(&declared.ty, &self.scope)?;
            let class = layout.class();
            if layout.words() == 2 {
                let key = match &layout {
                    Layout::Flat(flat) => flat.key.clone(),
                    Layout::Scalar(_)
                    | Layout::Object { .. }
                    | Layout::Array { .. }
                    | Layout::Function { .. }
                    | Layout::NullableObject
                    | Layout::OptionObject
                    | Layout::DynamicOption
                    | Layout::Dynamic(_) => None,
                };
                let key = key.ok_or(Problem::Broken("a flat value without a key"))?;
                let first = self.input(inputs, &declared.name, class)?;
                let second = self.input(inputs, &declared.name, class)?;
                locals.push(ValueWords::flat(first, second, key));
            } else {
                let local = self.input(inputs, &declared.name, class)?;
                locals.push(ValueWords::one(local));
            }
        }
        Ok(locals)
    }

    /// The bits and texts of the type parameters of a function, and the evidence for its needs.
    fn hidden_inputs(&mut self, function: &CoreFunction, inputs: &mut Inputs) -> Lowered<()> {
        self.scope = TypeScope::default();
        self.evidence.clear();
        self.needs.clear();
        if !function.type_parameters.is_empty() {
            let bits = self.input(inputs, "types", Class::Number)?;
            let fixed = self
                .shape
                .as_deref()
                .map_or_else(Vec::new, <[Layout]>::to_vec);
            self.scope = TypeScope {
                names: Names {
                    parameters: function.type_parameters.clone(),
                    chosen: Vec::new(),
                    fixed: function.fixed.clone(),
                },
                bits: Some(bits),
                fixed,
                ..TypeScope::default()
            };
        }
        let positions = self.context.type_texts.of(function.id).to_vec();
        self.scope.texts = self.text_inputs(function, &positions, inputs, "text")?;
        let positions = self.context.type_texts.rows_of(function.id).to_vec();
        let rows = self.text_inputs(function, &positions, inputs, "row")?;
        self.scope.rows.clone_from(&rows);
        for need in &function.needs {
            let evidence = self.input(inputs, "evidence", Class::Object)?;
            self.evidence.push(evidence);
            self.needs.push(need.of);
        }
        if let Some(bits) = self.scope.bits {
            let names = function.type_parameters.clone();
            let given = (&self.evidence.clone()[..], &function.needs[..]);
            let texts = mem::take(&mut self.scope.texts);
            let fixed = mem::take(&mut self.scope.fixed);
            self.scope = chosen::widen(self, names, bits, given)?;
            self.scope.fixed = fixed;
            self.scope.names.fixed.clone_from(&function.fixed);
            self.scope.texts.splice(0..0, texts);
            self.scope.rows = rows;
        }
        Ok(())
    }

    /// The texts of the type parameters of a function at these positions: the texts of types or
    /// the marks of row variables, or the texts of the rows.
    fn text_inputs(
        &mut self,
        function: &CoreFunction,
        positions: &[usize],
        inputs: &mut Inputs,
        kind: &str,
    ) -> Lowered<Vec<TypeText>> {
        let mut texts = Vec::new();
        for position in positions {
            let name = function.type_parameters.get(*position);
            let name = name.ok_or(Problem::Broken(
                "the text of a type parameter that is not there",
            ))?;
            let local = self.input(inputs, kind, Class::Object)?;
            texts.push(TypeText {
                name: name.clone(),
                local,
            });
        }
        Ok(texts)
    }
}
