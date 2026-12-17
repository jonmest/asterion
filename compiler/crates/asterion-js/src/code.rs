//! The code of functions and tests.
//!
//! Code is written as statements where JavaScript allows them, and otherwise as an expression.

use asterion_core::{
    Arithmetic, Body, Comparison, Expr, ExprId, Field, Function, Literal, Ty, VariableId,
};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::effects::calls::HANDLERS;
use crate::effects::cleanup;
use crate::effects::cleanup::Deferring;
use crate::effects::handlers;
use crate::effects::handlers::STOP;
use crate::effects::hidden::HiddenParameters;
use crate::keys::Keys;
use crate::matches;
use crate::names::Names;
use crate::traits::{Scope, Signatures};
use crate::values;

/// What happens to the value of a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// It is the result of the function.
    Result,
    /// It is the value of a block in the middle of an expression.
    Block,
    /// It is the value of a clause, which says how the code goes on.
    Clause,
    /// Nothing.
    Ignored,
}

/// What the code of every function needs to know about the others.
pub(crate) struct Shared {
    /// The names of all functions and implementations.
    pub(crate) functions: UnorderedMap<ItemId, String>,
    pub(crate) keys: Keys,
    pub(crate) hidden: HiddenParameters,
    /// The names of all traits.
    pub(crate) traits: UnorderedMap<ItemId, String>,
    pub(crate) signatures: Signatures,
}

/// The code of one function or test.
pub(crate) struct Code<'program> {
    pub(crate) body: &'program Body,
    /// The function, unless it is a test.
    pub(crate) own: Option<ItemId>,
    pub(crate) shared: &'program Shared,
    pub(crate) hidden_parameters: Vec<String>,
    /// Those that are evidence, in the order of the needs.
    evidence: Vec<String>,
    variables: UnorderedMap<VariableId, String>,
    /// The names of values that patterns look at more than once.
    pub(crate) named_values: UnorderedMap<ExprId, String>,
    /// The lists of deferred code, for the blocks that have some.
    pub(crate) deferred: UnorderedMap<ExprId, String>,
    /// The expressions that contain a `resume` for the clause around them.
    pub(crate) resuming: UnorderedSet<ExprId>,
    /// If a loop repeats the function, and closures can keep its parameters: the names of the
    /// variables that change, first those for `hidden_parameters`. Each round copies them, because a
    /// closure keeps its own round.
    pub(crate) changing: Option<Vec<String>>,
}

impl<'program> Code<'program> {
    pub(crate) fn new(
        body: &'program Body,
        own: Option<&'program Function>,
        shared: &'program Shared,
    ) -> Self {
        let mut names = Names::default();
        let mut variables = UnorderedMap::default();
        for (id, variable) in body.variables.iter() {
            variables.insert(id, names.unique(&variable.name));
        }
        let named_values = matches::name_values(body, &mut names);
        let deferred = cleanup::name_lists(body, &mut names);
        let hidden_parameters = own.map_or_else(Vec::new, |own| {
            shared.hidden_parameters(own.id, &own.type_parameters)
        });
        let evidence = own.map_or_else(Vec::new, |own| {
            shared.evidence_parameters(own.id, &own.type_parameters)
        });
        let mut code = Self {
            body,
            own: own.map(|own| own.id),
            shared,
            hidden_parameters,
            evidence,
            variables,
            named_values,
            deferred,
            resuming: handlers::resuming(body),
            changing: None,
        };
        let is_closure = |expr: &Expr| matches!(expr, Expr::Closure { .. });
        if code.ends_with_itself(body.value)
            && body.expressions.iter().any(|(_, expr)| is_closure(expr))
        {
            // Other names end in a number after `$`, never in a word.
            let keys = code.hidden_parameters.iter();
            let keys = keys.map(|name| format!("{name}$next"));
            let parameters = body.parameters.iter();
            let parameters = parameters.map(|id| names.unique(&body.variables[*id].name));
            code.changing = Some(keys.chain(parameters).collect());
        }
        code
    }

    /// The parameters of the function.
    pub(crate) fn parameters(&self) -> String {
        let mut parameters = self.inputs();
        if !self.body.effects.is_pure() {
            parameters.push(HANDLERS);
        }
        parameters.join(", ")
    }

    /// The parameters that another round of the loop changes.
    pub(crate) fn inputs(&self) -> Vec<&str> {
        match &self.changing {
            Some(names) => names.iter().map(String::as_str).collect(),
            None => self.kept_inputs(),
        }
    }

    /// The names of the parameters inside of the loop.
    pub(crate) fn kept_inputs(&self) -> Vec<&str> {
        let keys = self.hidden_parameters.iter().map(String::as_str);
        keys.chain(self.variables(&self.body.parameters)).collect()
    }

    pub(crate) fn variables(&self, ids: &[VariableId]) -> Vec<&str> {
        ids.iter().map(|id| self.variable(*id)).collect()
    }

    /// What evidence in the code refers to.
    fn scope(&self) -> Scope<'_> {
        Scope::new(&self.evidence)
    }

    pub(crate) fn statements(&self, id: ExprId, target: Target, depth: usize) -> String {
        let space = indent(depth);
        match &self.body.expressions[id] {
            Expr::Block { steps, value } => {
                if let Some(list) = self.deferred.get(&id) {
                    let value = *value;
                    let block = Deferring { list, steps, value };
                    return self.block_with_cleanup(block, target, depth);
                }
                let steps = steps.iter().map(|step| self.step(*step, depth));
                let steps: String = steps.collect();
                steps + &self.statements(*value, target, depth)
            }
            Expr::Match { value, arms }
                if target != Target::Ignored || arms.iter().all(|arm| arm.condition.is_none()) =>
            {
                self.branches(*value, arms, target, depth)
            }
            Expr::Call {
                used,
                arguments,
                effects,
            } if target == Target::Result && self.is_itself(used) => {
                let hidden = self.shared.hidden_arguments(used, self.scope());
                self.repeat(hidden, arguments, effects, depth)
            }
            Expr::Resume(value) if target == Target::Clause => {
                self.statements(*value, Target::Block, depth)
            }
            Expr::Literal(Literal::Unit) if matches!(target, Target::Result | Target::Block) => {
                format!("{space}return;\n")
            }
            Expr::Literal(_) | Expr::Variable(_) if target == Target::Ignored => String::new(),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Match { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Panic(_) => self.last(id, target, depth),
        }
    }

    /// A value that becomes one statement.
    fn last(&self, id: ExprId, target: Target, depth: usize) -> String {
        let space = indent(depth);
        match target {
            // In parentheses, the braces of a record are not a block.
            Target::Ignored => format!("{space}{};\n", self.operand(id, depth)),
            Target::Clause => format!("{space}return {STOP}({});\n", self.expr(id, depth)),
            Target::Result | Target::Block => format!("{space}return {};\n", self.expr(id, depth)),
        }
    }

    pub(crate) fn expr(&self, id: ExprId, depth: usize) -> String {
        match &self.body.expressions[id] {
            Expr::Literal(value) => values::literal(value),
            Expr::Variable(id) => self.variable(*id).to_owned(),
            Expr::Block { .. } => self.block(id, depth),
            Expr::Match { value, arms } => {
                let choice = self.choice(*value, arms, depth);
                choice.unwrap_or_else(|| self.block(id, depth))
            }
            Expr::Call {
                used,
                arguments,
                effects,
            } => {
                let hidden = self.shared.hidden_arguments(used, self.scope());
                let arguments = self.arguments(hidden, arguments, effects, depth);
                let function = self.shared.callee(used, self.scope());
                format!("{function}({arguments})")
            }
            Expr::Apply {
                function,
                arguments,
                effects,
            } => {
                let function = self.operand(*function, depth);
                let arguments = self.arguments(Vec::new(), arguments, effects, depth);
                format!("{function}({arguments})")
            }
            Expr::Function(used) => self.shared.function_value(used, self.scope()),
            Expr::Closure {
                parameters,
                effects,
                value,
            } => self.closure(parameters, effects, *value, depth),
            Expr::Perform { .. } | Expr::Handle { .. } | Expr::Resume(_) | Expr::Try { .. } => {
                self.effect(id, depth)
            }
            Expr::Tuple(parts) => format!("[{}]", self.list(parts, depth)),
            Expr::Create {
                variant, fields, ..
            } => self.create(variant.as_deref(), fields, depth),
            Expr::List { elements, rest, .. } => self.linked_list(elements, *rest, depth),
            Expr::Wrap { value, .. } => self.expr(*value, depth),
            Expr::Element { value, position } => {
                format!("{}[{position}]", self.operand(*value, depth))
            }
            Expr::Field { value, name } => format!("{}.{name}", self.operand(*value, depth)),
            Expr::Arithmetic { .. } | Expr::Negate { .. } | Expr::Compare { .. } => {
                self.calculation(id, depth)
            }
            // The block around it takes care of this.
            Expr::Defer(_) => String::new(),
            Expr::Not(operand) => format!("!{}", self.operand(*operand, depth)),
            Expr::Text { .. } => self.template(&[id], depth),
            Expr::BuiltIn {
                function,
                arguments,
            } => format!("$.{}({})", function.name(), self.list(arguments, depth)),
            Expr::Join(parts) => self.template(parts, depth),
            Expr::Panic(message) => format!("$.panic({})", self.expr(*message, depth)),
        }
    }

    fn calculation(&self, id: ExprId, depth: usize) -> String {
        let expr = &self.body.expressions[id];
        if let Expr::Arithmetic {
            operator,
            ty,
            left,
            right,
        } = expr
        {
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return format!("$.{}({})", ty.name(), calculation(*operator, &left, &right));
        }
        if let Expr::Compare {
            operator,
            left,
            right,
            ty,
        } = expr
        {
            let is_order = !matches!(operator, Comparison::Equal | Comparison::NotEqual);
            if is_order && *ty == Ty::String {
                // JavaScript compares the halves of characters such as emoji.
                let (left, right) = (self.expr(*left, depth), self.expr(*right, depth));
                return format!("$.compareText({left}, {right}) {} 0", symbol(*operator));
            }
            let (left, right) = (self.operand(*left, depth), self.operand(*right, depth));
            return format!("{left} {} {right}", symbol(*operator));
        }
        if let Expr::Negate { ty, operand } = expr {
            return format!("$.{}(-{})", ty.name(), self.operand(*operand, depth));
        }
        String::new()
    }

    /// Statements in the middle of an expression.
    fn block(&self, id: ExprId, depth: usize) -> String {
        let code = self.statements(id, Target::Block, depth + 1);
        let space = indent(depth);
        if self.resuming.contains(&id) {
            return format!("(yield* (function* () {{\n{code}{space}}})())");
        }
        format!("(() => {{\n{code}{space}}})()")
    }

    fn closure(
        &self,
        parameters: &[VariableId],
        effects: &Ty,
        value: ExprId,
        depth: usize,
    ) -> String {
        let mut parameters = self.variables(parameters);
        if !effects.is_pure() {
            parameters.push(HANDLERS);
        }
        self.arrow(&parameters.join(", "), value, depth)
    }

    pub(crate) fn arrow(&self, parameters: &str, value: ExprId, depth: usize) -> String {
        let needs_statements = matches!(
            self.body.expressions[value],
            Expr::Block { .. } | Expr::Match { .. }
        );
        if !needs_statements {
            return format!("({parameters}) => {}", self.operand(value, depth));
        }
        // Its result is not the result of the function around it.
        let code = self.statements(value, Target::Block, depth + 1);
        format!("({parameters}) => {{\n{code}{}}}", indent(depth))
    }

    /// The runtime puts the elements together, because a long list would be deeply nested here.
    fn linked_list(&self, elements: &[ExprId], rest: Option<ExprId>, depth: usize) -> String {
        let elements = self.list(elements, depth);
        match rest {
            Some(rest) => format!("$.list([{elements}], {})", self.expr(rest, depth)),
            None => format!("$.list([{elements}])"),
        }
    }

    /// An object. What kind of variant it is stands in `tag`.
    fn create(&self, variant: Option<&str>, fields: &[Field], depth: usize) -> String {
        let tag = variant.map(|variant| format!("tag: {}", values::string(variant)));
        let fields = fields.iter().map(|Field { name, value }| {
            let value = self.expr(*value, depth);
            // Without brackets, this name would set something else.
            if name == "__proto__" {
                return format!("[\"{name}\"]: {value}");
            }
            format!("{}: {value}", values::field(variant, name))
        });
        let parts: Vec<_> = tag.into_iter().chain(fields).collect();
        if parts.is_empty() {
            return "{}".to_owned();
        }
        format!("{{ {} }}", parts.join(", "))
    }

    /// Text with values in it. JavaScript writes whole numbers and `Bool` as Asterion does.
    fn template(&self, parts: &[ExprId], depth: usize) -> String {
        let parts = parts.iter().map(|part| {
            let expr = &self.body.expressions[*part];
            if let Expr::Literal(Literal::String(text)) = expr {
                return values::in_template(text);
            }
            let value = if let Expr::Text { value, .. } = expr {
                value
            } else {
                part
            };
            format!("${{{}}}", self.expr(*value, depth))
        });
        format!("`{}`", parts.collect::<String>())
    }

    /// An expression next to an operator.
    pub(crate) fn operand(&self, id: ExprId, depth: usize) -> String {
        let text = self.expr(id, depth);
        self.in_parentheses(id, &text)
    }

    /// Puts parentheses around the text of an expression, if an operator next to it needs them.
    pub(crate) fn in_parentheses(&self, id: ExprId, text: &str) -> String {
        let needs_parentheses = match &self.body.expressions[id] {
            Expr::Match { .. }
            | Expr::Compare { .. }
            | Expr::Closure { .. }
            | Expr::Create { .. } => true,
            Expr::Literal(Literal::Integer(value, _)) => *value < 0,
            Expr::Wrap { value, .. } => return self.in_parentheses(*value, text),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Tuple(_)
            | Expr::List { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Panic(_) => false,
        };
        if needs_parentheses {
            format!("({text})")
        } else {
            text.to_owned()
        }
    }

    pub(crate) fn list(&self, ids: &[ExprId], depth: usize) -> String {
        let values: Vec<_> = ids.iter().map(|id| self.expr(*id, depth)).collect();
        values.join(", ")
    }

    pub(crate) fn variable(&self, id: VariableId) -> &str {
        self.variables.get(&id).map_or("undefined", String::as_str)
    }
}

pub(crate) fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

fn calculation(operator: Arithmetic, left: &str, right: &str) -> String {
    match operator {
        Arithmetic::Add => format!("{left} + {right}"),
        Arithmetic::Subtract => format!("{left} - {right}"),
        Arithmetic::Multiply => format!("{left} * {right}"),
        Arithmetic::Divide => format!("$.divide({left}, {right})"),
        Arithmetic::Remainder => format!("$.remainder({left}, {right})"),
    }
}

fn symbol(operator: Comparison) -> &'static str {
    match operator {
        Comparison::Equal => "===",
        Comparison::NotEqual => "!==",
        Comparison::Less => "<",
        Comparison::LessOrEqual => "<=",
        Comparison::Greater => ">",
        Comparison::GreaterOrEqual => ">=",
    }
}
