//! The code of functions and tests.
//!
//! Code is written as statements where JavaScript allows them, and otherwise as an expression.

use std::cell::RefCell;

use asterion_core::{Body, Expr, ExprId, Float, Function, Known, Literal, Number, VariableId};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::code::loops::{self, Around, Frame, FrameState, Written};
use crate::code::matches;
use crate::constants::Constants;
use crate::effects::calls::{HANDLERS, InnerFunction};
use crate::effects::cleanup;
use crate::effects::cleanup::Deferring;
use crate::effects::handlers;
use crate::effects::handlers::STOP;
use crate::effects::hidden::HiddenParameters;
use crate::effects::waiting::{Mode, ResumeStyle, WaitEnv, Waiting, WaitingPlan};
use crate::effects::yields::Yields;
use crate::keys::Keys;
use crate::marks::Marks;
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
    /// It is the value of a variable that is already declared.
    Variable(VariableId),
    /// It is a value that patterns look at, whose name is already declared.
    Named(ExprId),
    /// Nothing.
    Ignored,
}

impl Target {
    /// Whether nothing else runs after the statement, because it is a `return`.
    pub(crate) fn leaves(self) -> bool {
        match self {
            Self::Result | Self::Block | Self::Clause => true,
            Self::Variable(_) | Self::Named(_) | Self::Ignored => false,
        }
    }
}

impl Shared {
    /// The variable that keeps a value outside of functions.
    pub(crate) fn value(&self, id: ItemId) -> String {
        let function = self.functions.get(&id);
        format!("{}$value", function.map_or("", String::as_str))
    }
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
    pub(crate) waiting: WaitingPlan,
    /// The declarations of the library that loops know (EXP-19).
    pub(crate) known: Known,
    /// The places of calls, whose marks are in the code while it is written.
    pub(crate) marks: Marks,
    pub(crate) constants: RefCell<Constants>,
}

/// The code of one function or test.
pub(crate) struct Code<'program> {
    pub(crate) body: &'program Body,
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
    /// The expressions that contain a `return`, `break`, or `continue`.
    pub(crate) jumping: UnorderedSet<ExprId>,
    /// What the code that is being written is inside of. The innermost is the last one.
    pub(crate) frames: RefCell<Vec<Frame>>,
    /// The calls that end the function by calling it again (EXP-30).
    pub(crate) tail_calls: Vec<ExprId>,
    /// If a loop repeats the function, and closures can keep its parameters: the names of the
    /// variables that change, first those for `hidden_parameters`. Each round copies them, because a
    /// closure keeps its own round.
    pub(crate) changing: Option<Vec<String>>,
    /// The copy key of the enclosing function in this compiled copy.
    pub(crate) waiting: Waiting,
    /// Waiting environment at the root of this function or test.
    pub(crate) root_env: WaitEnv,
    /// Whether this function itself compiles to a generator.
    pub(crate) body_mode: Mode,
    /// Which expressions in the body emit `yield*`.
    pub(crate) yields: Yields,
}

impl<'program> Code<'program> {
    pub(crate) fn new(
        body: &'program Body,
        own: Option<&'program Function>,
        waiting: &Waiting,
        shared: &'program Shared,
    ) -> Self {
        let mut names = Names::default();
        let mut variables = UnorderedMap::default();
        for (id, variable) in body.variables.iter() {
            // The part of a tuple is called `state.0`.
            variables.insert(id, names.unique(&variable.name.replace('.', "_")));
        }
        let named_values = matches::name_values(body, &mut names);
        let deferred = cleanup::name_lists(body, &mut names);
        let hidden_parameters = own.map_or_else(Vec::new, |own| {
            shared.hidden_parameters(own.id, &own.type_parameters)
        });
        let mut evidence = own.map_or_else(Vec::new, |own| {
            shared.evidence_parameters(own.id, &own.type_parameters)
        });
        handlers::name_clause_evidence(body, &mut evidence, &mut names);
        let root_env = own.map_or_else(WaitEnv::default, |own| {
            shared.waiting.function_env(own.id, waiting)
        });
        let body_mode = if own.is_some_and(|own| shared.waiting.is_generator(own.id, waiting)) {
            Mode::Waiting
        } else {
            Mode::Plain
        };
        let yields = Yields::new(body, &root_env, body_mode, &shared.waiting);
        let mut code = Self {
            body,
            shared,
            hidden_parameters,
            evidence,
            variables,
            named_values,
            deferred,
            resuming: handlers::containing(body, |expr| matches!(expr, Expr::Resume(_))),
            jumping: handlers::containing(body, loops::is_jump),
            frames: RefCell::default(),
            tail_calls: own.map_or_else(Vec::new, |own| body.tail_calls(own.id)),
            changing: None,
            waiting: waiting.clone(),
            root_env,
            body_mode,
            yields,
        };
        let is_closure = |expr: &Expr| matches!(expr, Expr::Closure { .. });
        if code.repeats() && body.expressions.iter().any(|(_, expr)| is_closure(expr)) {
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
    pub(crate) fn scope(&self) -> Scope<'_> {
        Scope::new(&self.evidence)
    }

    /// The name of a parameter for evidence, also of a clause.
    pub(crate) fn evidence_name(&self, position: usize) -> &str {
        self.evidence
            .get(position)
            .map_or("undefined", String::as_str)
    }

    pub(crate) fn statements(&self, id: ExprId, target: Target, depth: usize) -> String {
        match &self.body.expressions[id] {
            Expr::Block { steps, value } => {
                if let Some(found) = self.shared.known.for_loop(self.body, steps, *value) {
                    return self.emit_known_loop(&found, depth) + &nothing(target, depth);
                }
                if let Some(list) = self.deferred.get(&id) {
                    let value = *value;
                    let block = Deferring { list, steps, value };
                    return self.deferring(id, block, target, depth);
                }
                let steps = steps.iter().map(|step| self.step(*step, depth));
                steps.collect::<String>() + &self.statements(*value, target, depth)
            }
            Expr::Match { value, arms } => self.branches(*value, arms, target, depth),
            Expr::Call {
                used,
                arguments,
                effects,
            } if target == Target::Result && self.is_repeat(id) => {
                let hidden = self.shared.hidden_arguments(used, self.scope());
                self.repeat(hidden, arguments, effects, depth)
            }
            Expr::Resume(value) if target == Target::Clause => {
                self.statements(*value, Target::Block, depth)
            }
            Expr::Literal(Literal::Unit) if matches!(target, Target::Result | Target::Block) => {
                format!("{}return;\n", indent(depth))
            }
            Expr::Literal(_) | Expr::Variable(_) if target == Target::Ignored => String::new(),
            Expr::Assign { variable, value } => self.assign(*variable, *value, target, depth),
            Expr::Loop { id, body } => self.loop_(*id, *body, depth) + &nothing(target, depth),
            Expr::Break(_) | Expr::Continue(_) | Expr::Return(_) => self.jump(id, depth),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::Array { .. }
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
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Panic(_) => self.last(id, target, depth),
        }
    }

    fn deferring(&self, id: ExprId, block: Deferring<'_>, target: Target, depth: usize) -> String {
        // The deferred code sees the value that the variable had before, so the block is an expression.
        if let Target::Variable(variable) = target
            && self.body.variables[variable].is_mutable
        {
            return self.last(id, target, depth);
        }
        self.block_with_cleanup(block, target, depth)
    }

    fn assign(&self, variable: VariableId, value: ExprId, target: Target, depth: usize) -> String {
        let assigned = self.statements(value, Target::Variable(variable), depth);
        assigned + &nothing(target, depth)
    }

    /// A value that becomes one statement.
    fn last(&self, id: ExprId, target: Target, depth: usize) -> String {
        let space = indent(depth);
        match target {
            // In parentheses, the braces of a record are not a block.
            Target::Ignored => {
                let text = self.expr(id, depth);
                let text = if text.starts_with("yield") {
                    text
                } else {
                    self.in_parentheses(id, &text)
                };
                format!("{space}{text};\n")
            }
            Target::Variable(variable) => {
                format!(
                    "{space}{} = {};\n",
                    self.variable(variable),
                    self.expr(id, depth)
                )
            }
            Target::Named(value) => {
                let name = self
                    .named_values
                    .get(&value)
                    .map_or("undefined", String::as_str);
                format!("{space}{name} = {};\n", self.expr(id, depth))
            }
            Target::Clause => format!("{space}return {STOP}({});\n", self.expr(id, depth)),
            Target::Result | Target::Block => format!("{space}return {};\n", self.expr(id, depth)),
        }
    }

    pub(crate) fn expr(&self, id: ExprId, depth: usize) -> String {
        match &self.body.expressions[id] {
            Expr::Literal(value) => values::literal(value),
            Expr::Variable(id) => self.variable(*id).to_owned(),
            Expr::Block { .. } | Expr::Loop { .. } => self.block(id, depth),
            Expr::Assign { .. } | Expr::Break(_) | Expr::Continue(_) | Expr::Return(_) => {
                self.change(id, depth)
            }
            Expr::Match { value, arms } => {
                let choice = self.choice(*value, arms, depth);
                choice.unwrap_or_else(|| self.block(id, depth))
            }
            Expr::Call { .. } => self.call_expr(id, depth),
            Expr::Apply { .. } => self.apply_expr(id, depth),
            Expr::Function(used) => self
                .shared
                .value_of_function(used, self.scope(), &self.env()),
            Expr::Value(value) => self.shared.value(*value),
            Expr::Closure {
                parameters,
                effects,
                value,
            } => self.closure(parameters, effects, *value, depth),
            Expr::Perform { .. } | Expr::Handle { .. } | Expr::Resume(_) | Expr::Try { .. } => {
                self.effect(id, depth)
            }
            Expr::Tuple(_) | Expr::Array { .. } | Expr::Create { .. } | Expr::List { .. } => {
                self.created(id, depth)
            }
            Expr::Wrap { value, .. } => self.expr(*value, depth),
            Expr::Element { .. } | Expr::Field { .. } => self.part(id, depth),
            Expr::Arithmetic { .. } | Expr::Negate { .. } | Expr::Compare { .. } => {
                self.calculation(id, depth)
            }
            // The block around it takes care of this.
            Expr::Defer { .. } => String::new(),
            Expr::Not(operand) => format!("!{}", self.operand(*operand, depth)),
            Expr::Text { .. } => self.template(id, &[id], depth),
            Expr::BuiltIn { .. } => self.built_in_expr(id, depth),
            Expr::Join(parts) => self.template(id, parts, depth),
            Expr::Panic(message) => format!("$.panic({})", self.expr(*message, depth)),
        }
    }

    /// An assignment, or what leaves code, in the middle of an expression.
    fn change(&self, id: ExprId, depth: usize) -> String {
        if let Expr::Assign { variable, value } = &self.body.expressions[id] {
            let (name, value) = (self.variable(*variable), self.expr(*value, depth));
            return format!("void ({name} = {value})");
        }
        self.throw(id, depth)
    }

    /// Statements in the middle of an expression.
    fn block(&self, id: ExprId, depth: usize) -> String {
        let code = self.inside(Around::Inner, || {
            self.statements(id, Target::Block, depth + 1)
        });
        let Written { code, .. } = code;
        let space = indent(depth);
        if self.resuming.contains(&id) || self.yields.contains(id, self.branch()) {
            return format!("(yield* (function* () {{\n{code}{space}}})())");
        }
        format!("(() => {{\n{code}{space}}})()")
    }

    /// A function that only JavaScript needs.
    pub(crate) fn arrow(&self, parameters: &str, value: ExprId, depth: usize) -> String {
        self.arrow_inside(Around::Inner, parameters, value, depth)
    }

    pub(crate) fn arrow_inside(
        &self,
        around: Around,
        parameters: &str,
        value: ExprId,
        depth: usize,
    ) -> String {
        let state = FrameState {
            around,
            mode: Mode::Plain,
            resume: ResumeStyle::Plain,
            env: self.env(),
        };
        let part = InnerFunction {
            parameters,
            value,
            depth,
        };
        self.arrow_in(state, part)
    }

    /// An expression next to an operator.
    pub(crate) fn operand(&self, id: ExprId, depth: usize) -> String {
        let text = self.expr(id, depth);
        self.in_parentheses(id, &text)
    }

    /// Puts parentheses around the text of an expression, if an operator next to it needs them.
    pub(crate) fn in_parentheses(&self, id: ExprId, text: &str) -> String {
        if text.starts_with("yield ") || text.starts_with("yield*") {
            return format!("({text})");
        }
        let needs_parentheses = match &self.body.expressions[id] {
            Expr::Match { .. }
            | Expr::Compare { .. }
            | Expr::Assign { .. }
            | Expr::Closure { .. }
            | Expr::Create { .. } => true,
            Expr::Literal(Literal::Integer(value, _)) => *value < 0,
            Expr::Literal(Literal::Float(digits, _)) => digits.starts_with('-'),
            Expr::Arithmetic { ty, .. } | Expr::Negate { ty, .. } => {
                *ty == Number::Float(Float::F64)
            }
            Expr::Wrap { value, .. } => return self.in_parentheses(*value, text),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Block { .. }
            | Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Tuple(_)
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer { .. }
            | Expr::Try { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_)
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

    /// The mark of a call, which stands before its `(` until the places of all calls are known.
    pub(crate) fn mark(&self, id: ExprId) -> String {
        self.shared.marks.mark(self.body.places.get(id))
    }

    pub(crate) fn variable(&self, id: VariableId) -> &str {
        self.variables.get(&id).map_or("undefined", String::as_str)
    }
}

pub(crate) fn indent(depth: usize) -> String {
    "  ".repeat(depth)
}

/// What follows statements whose value is `()`.
fn nothing(target: Target, depth: usize) -> String {
    let space = indent(depth);
    match target {
        Target::Result | Target::Block => format!("{space}return;\n"),
        Target::Clause => format!("{space}return {STOP}();\n"),
        Target::Variable(_) | Target::Named(_) | Target::Ignored => String::new(),
    }
}
