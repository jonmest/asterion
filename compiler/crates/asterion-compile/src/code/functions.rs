//! Calls, and functions as values.

use std::mem;

use asterion_check::{Defaulted, Placed, Use};
use asterion_core::{
    BuiltIn, Effects, Evidence, Expr, ExprId as CoreId, Literal, Step, Used, VariableId,
};
use asterion_diag::ErrorReported;
use asterion_resolve::{
    Argument, Closure, DefaultValue, ExprId, Foreign, ItemKind, Pattern, PatternId,
};
use asterion_span::{Anchor, ItemId, NodeId, Symbol};

use crate::code::effects::handlers::Operation;
use crate::code::expressions;
use crate::code::lowering::Lowering;

/// What a variable for an argument or parameter without a name is called.
const UNNAMED: &str = "value";

/// An argument of a call.
struct Passed {
    /// The name of the parameter if it is written, and otherwise another one.
    name: String,
    /// The code.
    source: ExprId,
    value: CoreId,
    /// The parameter, counted from zero.
    position: usize,
}

/// The arguments of a call, in the order of the parameters.
pub(crate) struct Ordered {
    /// Keep the values that are needed later than in the code.
    pub(crate) steps: Vec<Step>,
    pub(crate) arguments: Box<[CoreId]>,
}

/// The parameters of a closure or clause.
pub(crate) struct Parameters {
    pub(crate) variables: Vec<VariableId>,
    /// Take the arguments apart.
    pub(crate) steps: Vec<Step>,
}

impl Lowering<'_, '_> {
    /// `f(a)`
    pub(crate) fn call(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(function);
        if let Some(placed) = self.code.checked.placed.get(&id)
            && !matches!(placed, Placed::Library(_))
        {
            return self.placed(id, placed, arguments);
        }
        if let asterion_resolve::Expr::Operation { effect, name } =
            self.code.body.expressions[function].content
        {
            let operation = Operation {
                id: function,
                effect,
                name,
            };
            return self.operation_call(id, operation, arguments);
        }
        if let asterion_resolve::Expr::Resume = self.code.body.expressions[function].content {
            let &[value] = &self.values(arguments)?[..] else {
                return Err(self.broken(node, "`resume` has one argument"));
            };
            return Ok(Expr::Resume(value));
        }
        if let Some(attempt) = self.attempt(id, function, arguments)? {
            return Ok(attempt);
        }
        let content = &self.code.body.expressions[function].content;
        if let asterion_resolve::Expr::Function(_) | asterion_resolve::Expr::FunctionOf { .. } =
            content
        {
            return self.direct_call(function, id, None, arguments);
        }
        if let asterion_resolve::Expr::Constructor(_) = self.code.body.expressions[function].content
        {
            let creator = self.creator(function)?;
            let values = self.values(arguments)?;
            let ty = self.ty_of(id)?;
            return self.create(creator, ty, values, node);
        }
        Ok(Expr::Apply {
            function: self.expr(function)?,
            arguments: self.values(arguments)?.into(),
            effects: self.effects(id)?,
        })
    }

    /// `a.f(b)`
    pub(crate) fn method_call(
        &mut self,
        id: ExprId,
        receiver: ExprId,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        self.direct_call(id, id, Some(receiver), arguments)
    }

    pub(crate) fn values(&mut self, arguments: &[Argument]) -> Result<Vec<CoreId>, ErrorReported> {
        let values = arguments.iter().map(|argument| self.expr(argument.value));
        values.collect()
    }

    /// Calls the function that `name` refers to.
    fn direct_call(
        &mut self,
        name: ExprId,
        call: ExprId,
        receiver: Option<ExprId>,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let mut used = self.used_function(name)?;
        let first = arguments.first().map(|argument| argument.value);
        let Ordered {
            steps,
            mut arguments,
        } = self.ordered(call, receiver, arguments)?;
        // A function of the standard library that stops the program on behalf of its caller is
        // told where the call is (MODE-26).
        if let Some(Placed::Library(twin)) = self.code.checked.placed.get(&call) {
            let twin = twin.clone();
            let is_echo = self.code.context.is_echo(used.function);
            used = self.used(&twin, self.node(name))?;
            let place = match first {
                Some(value) if is_echo => self.place_of_echo(value),
                _ => self.place_of(call),
            };
            let place = place.unwrap_or_default();
            let place = self.value(Literal::String(place));
            arguments = [&[place], &arguments[..]].concat().into();
        }
        let effects = self.effects(call)?;
        let call = if self.is_intrinsic(used.function) {
            self.intrinsic(&used, arguments, effects, self.node(name))?
        } else {
            Expr::Call {
                used,
                arguments,
                effects,
            }
        };
        Ok(self.after(steps, call))
    }

    /// The arguments of a call, in the order of the parameters.
    pub(crate) fn ordered(
        &mut self,
        call: ExprId,
        receiver: Option<ExprId>,
        arguments: &[Argument],
    ) -> Result<Ordered, ErrorReported> {
        let mut passed = self.passed(call, receiver, arguments)?;
        let is_sorted = passed.is_sorted_by_key(|argument| argument.position);
        let mut steps = Vec::new();
        if !is_sorted {
            // Arguments are evaluated in the order of the code, and not of the parameters
            // (EXP-03).
            for argument in &mut passed {
                let ty = self.ty_of(argument.source)?;
                let variable = self.variable(argument.name.clone(), ty);
                steps.push(self.keep(variable, argument.value));
                argument.value = self.expressions.alloc(Expr::Variable(variable));
            }
            passed.sort_by_key(|argument| argument.position);
        }
        // A parameter that the call leaves out gets its default value. It has no effects, so it
        // can come after the arguments (EXP-08).
        let defaults = self.code.checked.defaults.get(&call).cloned();
        for default in defaults.iter().flatten() {
            passed.push(Passed {
                name: UNNAMED.to_owned(),
                source: call,
                value: self.default_value(call, *default)?,
                position: default.position,
            });
        }
        passed.sort_by_key(|argument| argument.position);
        let arguments = passed.iter().map(|argument| argument.value);
        Ok(Ordered {
            steps,
            arguments: arguments.collect(),
        })
    }

    /// The arguments of a call, in the order of the code.
    fn passed(
        &mut self,
        call: ExprId,
        receiver: Option<ExprId>,
        arguments: &[Argument],
    ) -> Result<Vec<Passed>, ErrorReported> {
        let node = self.node(call);
        let positions = self.code.checked.arguments.get(&call);
        let positions = positions.ok_or_else(|| self.broken(node, "a call was not checked"))?;
        let mut passed = Vec::new();
        if let Some(receiver) = receiver {
            passed.push(Passed {
                name: UNNAMED.to_owned(),
                source: receiver,
                value: self.expr(receiver)?,
                position: 0,
            });
        }
        for (argument, position) in arguments.iter().zip(positions) {
            let label = argument.label.map(|label| self.code.project.text(label));
            passed.push(Passed {
                name: label.unwrap_or_else(|| UNNAMED.to_owned()),
                source: argument.value,
                value: self.expr(argument.value)?,
                position: *position,
            });
        }
        Ok(passed)
    }

    /// The default value of a parameter that `call` leaves out.
    fn default_value(&mut self, call: ExprId, default: Defaulted) -> Result<CoreId, ErrorReported> {
        let node = self.node(call);
        let value = match default.value {
            DefaultValue::Literal(literal) => {
                Expr::Literal(self.literal(literal, Some(default.ty), node)?)
            }
            DefaultValue::Negative(literal) => {
                let literal = self.literal(literal, Some(default.ty), node)?;
                Expr::Literal(expressions::negative(literal))
            }
            DefaultValue::Empty => {
                let elements = Box::default();
                let ty = self.default_type(default, node)?;
                if let asterion_core::Ty::Array(_) = ty {
                    Expr::Array { ty, elements }
                } else {
                    let rest = None;
                    Expr::List { ty, elements, rest }
                }
            }
            DefaultValue::Variant(name) => {
                let ty = self.default_type(default, node)?;
                Expr::Create {
                    ty,
                    variant: Some(self.code.project.text(name)),
                    fields: Box::default(),
                }
            }
            DefaultValue::Constant(item) => Expr::Value(item),
            DefaultValue::Error(error) => return Err(error),
            DefaultValue::Tagged { tag, text } => self.tagged(default, tag, text, node)?,
            DefaultValue::Caller => {
                let anchor = Anchor {
                    item: self.code.item,
                    node,
                };
                let site = self.code.project.file(anchor.item.file).site(anchor);
                let site =
                    site.ok_or_else(|| self.broken(node, "the place of a call is not known"))?;
                Expr::Literal(Literal::String(site))
            }
        };
        Ok(self.expressions.alloc(value))
    }

    /// `duration"5s"` as a default value: the call of the function of the tag, without values.
    // [EXP-65]
    fn tagged(
        &mut self,
        default: Defaulted,
        tag: ItemId,
        text: Symbol,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let values = self.ty(default.values, node)?;
        let text = Expr::Literal(Literal::String(self.code.project.text(text)));
        let texts = Expr::Array {
            ty: asterion_core::Ty::Array(Box::new(asterion_core::Ty::String)),
            elements: [self.expressions.alloc(text)].into(),
        };
        let values = Expr::Array {
            ty: values,
            elements: Box::default(),
        };
        let used = Used {
            function: tag,
            types: Box::default(),
            evidence: Box::default(),
            member: None,
        };
        Ok(Expr::Call {
            used,
            arguments: [texts, values].map(|it| self.expressions.alloc(it)).into(),
            effects: Effects::none(),
        })
    }

    fn default_type(
        &mut self,
        default: Defaulted,
        node: NodeId,
    ) -> Result<asterion_core::Ty, ErrorReported> {
        let ty = self.code.translation().ty(default.ty);
        ty.ok_or_else(|| self.broken(node, "a type is not in Core"))
    }

    /// The function that an expression refers to.
    pub(crate) fn used_function(&mut self, id: ExprId) -> Result<Used, ErrorReported> {
        let node = self.node(id);
        let found = self.code.checked.functions.get(&id);
        let found = found.ok_or_else(|| self.broken(node, "it is not known what this calls"))?;
        self.used(found, node)
    }

    /// A function that is used in the code, in Core.
    pub(crate) fn used(&mut self, found: &Use, node: NodeId) -> Result<Used, ErrorReported> {
        let called = asterion_check::called(found, self.code.context);
        let called = called.ok_or_else(|| self.broken(node, "a trait has no implementation"))?;
        let translation = self.code.translation();
        let types = translation.all(&called.arguments);
        let types = types.ok_or_else(|| self.broken(node, "a type is not in Core"))?;
        let evidence = translation.all_evidence(&called.evidence);
        let evidence = evidence.ok_or_else(|| self.broken(node, "evidence is not in Core"))?;
        // If a function of a trait runs, the implementation has none of its own. So when it calls
        // itself on `Self`, it is clear which one is meant (EXP-30).
        let is_itself = called.item == self.code.item
            && matches!(&evidence[..], [Evidence::Parameter { position: 0, path }, ..]
                if path.is_empty());
        let member = called.member.filter(|_| !is_itself);
        let member = member.map(|name| self.code.project.text(name));
        Ok(Used {
            function: called.item,
            types,
            evidence,
            member,
        })
    }

    /// `f` without arguments after it.
    pub(crate) fn function(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let used = self.used_function(id)?;
        if self.is_intrinsic(used.function) {
            let node = self.node(id);
            return Err(self.broken(node, "this function can only be called"));
        }
        Ok(Expr::Function(used))
    }

    /// Whether a function is built into the compiler.
    fn is_intrinsic(&self, function: ItemId) -> bool {
        let item = self.code.project.item(function);
        item.is_some_and(|item| item.kind == ItemKind::ExternFunction(Foreign::Intrinsic))
    }

    /// The evidence for `Ord` that an operation of a map gets as its last argument, because its declaration
    /// asks for it (decision 0115).
    fn order_of_keys(&mut self, used: &Used) -> Option<CoreId> {
        let [evidence] = &used.evidence[..] else {
            return None;
        };
        let key = used.types.first()?.clone();
        let order = Used::order(used.function, key, evidence.clone());
        Some(self.expressions.alloc(Expr::Function(order)))
    }

    fn intrinsic(
        &mut self,
        used: &Used,
        mut arguments: Box<[CoreId]>,
        effects: Effects,
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let name = self.code.project.text(used.function.name);
        if let ("stop", [message]) = (name.as_str(), &arguments[..]) {
            return Ok(Expr::Panic(*message));
        }
        if let Some(function) = BuiltIn::named(&name) {
            if let BuiltIn::Collection(operation) = function
                && operation.takes_order()
            {
                let order = self.order_of_keys(used);
                arguments = arguments.into_iter().chain(order).collect();
            }
            return Ok(Expr::BuiltIn {
                function,
                arguments,
                effects,
            });
        }
        Err(self.broken(node, "the compiler does not have this function"))
    }

    /// `fn(x) x + 1`
    pub(crate) fn closure(&mut self, id: ExprId, closure: &Closure) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let asterion_core::Ty::Function { effects, .. } = self.ty_of(id)? else {
            return Err(self.broken(node, "a closure is not a function"));
        };
        let patterns = closure.parameters.iter().map(|parameter| parameter.pattern);
        let Parameters { variables, steps } = self.parameters(patterns)?;
        // A closure uses the handlers of the place where it is called (EFF-30).
        let around = mem::take(&mut self.handlers);
        let streams = mem::take(&mut self.streams);
        let answering = mem::take(&mut self.answering);
        let value = self.after_steps(steps, closure.value);
        self.answering = answering;
        self.handlers = around;
        self.streams = streams;
        Ok(Expr::Closure {
            parameters: variables.into(),
            effects: *effects,
            value: value?,
        })
    }

    /// Declares the variables of parameters that can be patterns.
    pub(crate) fn parameters(
        &mut self,
        patterns: impl Iterator<Item = PatternId>,
    ) -> Result<Parameters, ErrorReported> {
        let mut variables = Vec::new();
        let mut steps = Vec::new();
        for id in patterns {
            let pattern = &self.code.body.patterns[id].content;
            if let Pattern::Variable(local, None) = pattern {
                variables.push(self.declare(*local)?);
                continue;
            }
            let variable = self.unnamed_parameter(id)?;
            variables.push(variable);
            if *pattern != Pattern::Wildcard {
                let value = self.expressions.alloc(Expr::Variable(variable));
                let pattern = self.pattern(id)?;
                steps.push(Step { pattern, value });
            }
        }
        Ok(Parameters { variables, steps })
    }

    fn unnamed_parameter(&mut self, pattern: PatternId) -> Result<VariableId, ErrorReported> {
        let node = self.code.body.patterns[pattern].node;
        let ty = self.code.checked.patterns.get(&pattern).copied();
        let ty = self.ty(ty, node)?;
        Ok(self.variable(UNNAMED.to_owned(), ty))
    }
}
