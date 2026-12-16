//! Calls, and functions as values.

use std::mem;

use asterion_core::{Expr, ExprId as CoreId, VariableId};
use asterion_diag::ErrorReported;
use asterion_resolve::{Argument, Closure, ExprId, ItemKind, Pattern, PatternId};
use asterion_span::{ItemId, NodeId};

use crate::code::lowering::Lowering;

/// What a variable for an argument or parameter without a name is called.
const UNNAMED: &str = "value";

/// A function that the code mentions.
struct Used {
    function: ItemId,
    /// What its type parameters stand for.
    types: Box<[asterion_core::Ty]>,
}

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

impl Lowering<'_, '_> {
    /// `f(a)`
    pub(crate) fn call(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
    ) -> Result<Expr, ErrorReported> {
        let node = self.node(function);
        if let asterion_resolve::Expr::Operation { .. } =
            self.code.body.expressions[function].content
        {
            return self.raise(id, arguments);
        }
        if let asterion_resolve::Expr::Function(_) = self.code.body.expressions[function].content {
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
        let Used { function, types } = self.used_function(name)?;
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
        let arguments = passed.iter().map(|argument| argument.value);
        let arguments: Box<[_]> = arguments.collect();
        let effects = self.effects(call)?;
        let call = if self.is_intrinsic(function) {
            self.intrinsic(function, &arguments, self.node(name))?
        } else {
            Expr::Call {
                function,
                types,
                arguments,
                effects,
            }
        };
        Ok(self.after(steps, call))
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

    /// The function that an expression refers to.
    fn used_function(&mut self, id: ExprId) -> Result<Used, ErrorReported> {
        let node = self.node(id);
        let found = self.code.checked.functions.get(&id);
        let found = found.ok_or_else(|| self.broken(node, "it is not known what this calls"))?;
        let types = self.code.core_types(&found.arguments);
        let types = types.ok_or_else(|| self.broken(node, "a type is not in Core"))?;
        let function = found.item;
        Ok(Used { function, types })
    }

    /// `f` without arguments after it.
    pub(crate) fn function(&mut self, id: ExprId) -> Result<Expr, ErrorReported> {
        let Used { function, types } = self.used_function(id)?;
        if self.is_intrinsic(function) {
            let node = self.node(id);
            return Err(self.broken(node, "this function can only be called"));
        }
        Ok(Expr::Function { function, types })
    }

    /// Whether a function is built into the compiler.
    fn is_intrinsic(&self, function: ItemId) -> bool {
        let item = self.code.project.item(function);
        item.is_some_and(|item| item.kind == ItemKind::ExternFunction)
    }

    fn intrinsic(
        &mut self,
        function: ItemId,
        arguments: &[CoreId],
        node: NodeId,
    ) -> Result<Expr, ErrorReported> {
        let name = self.code.project.text(function.name);
        if let ("stop", [message]) = (name.as_str(), arguments) {
            return Ok(Expr::Panic(*message));
        }
        Err(self.broken(node, "the compiler does not have this function"))
    }

    /// `|x| x + 1`
    pub(crate) fn closure(&mut self, id: ExprId, closure: &Closure) -> Result<Expr, ErrorReported> {
        let node = self.node(id);
        let asterion_core::Ty::Function { effects, .. } = self.ty_of(id)? else {
            return Err(self.broken(node, "a closure is not a function"));
        };
        let mut parameters = Vec::new();
        let mut steps = Vec::new();
        for parameter in &closure.parameters {
            let id = parameter.pattern;
            let pattern = &self.code.body.patterns[id].content;
            if let Pattern::Variable(local, None) = pattern {
                parameters.push(self.declare(*local)?);
                continue;
            }
            let variable = self.unnamed_parameter(id)?;
            parameters.push(variable);
            if *pattern != Pattern::Wildcard {
                let value = self.expressions.alloc(Expr::Variable(variable));
                let pattern = self.pattern(id)?;
                steps.push(asterion_core::Step { pattern, value });
            }
        }
        // A closure uses the handlers of the place where it is called (EFF-30).
        let around = mem::take(&mut self.handlers);
        let value = self.expr(closure.value);
        self.handlers = around;
        let value = value?;
        let value = if steps.is_empty() {
            value
        } else {
            let steps = steps.into();
            self.expressions.alloc(Expr::Block { steps, value })
        };
        Ok(Expr::Closure {
            parameters: parameters.into(),
            effects: *effects,
            value,
        })
    }

    fn unnamed_parameter(&mut self, pattern: PatternId) -> Result<VariableId, ErrorReported> {
        let node = self.code.body.patterns[pattern].node;
        let ty = self.code.checked.patterns.get(&pattern).copied();
        let ty = self.ty(ty, node)?;
        Ok(self.variable(UNNAMED.to_owned(), ty))
    }
}
