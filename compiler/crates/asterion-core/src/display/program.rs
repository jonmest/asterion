//! Core as text, to read it and to test what creates it.

use std::fmt::{self, Display, Formatter};

use asterion_span::ItemId;

use crate::built_in::{Arithmetic, Comparison};
use crate::display::types::{After, TypeArguments};
use crate::foreign::Foreign;
use crate::pattern::{Length, Pattern};
use crate::tree::{
    Arm, Body, Clause, Effects, Expr, ExprId, Field, Function, Handler, Literal, PatternId,
    Program, Return, Step, Test, VariableId,
};

impl Display for Program {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for foreign in &self.foreign {
            let Foreign { name, file, .. } = foreign;
            writeln!(f, "extern fn {name} from {file} -> {}", foreign.result)?;
        }
        for function in &self.functions {
            self.function(f, function)?;
        }
        for value in &self.values {
            writeln!(f, "let {}", self.value(*value))?;
        }
        for implementation in &self.implementations {
            self.implementation(f, implementation)?;
        }
        for test in &self.tests {
            self.test(f, test)?;
        }
        Ok(())
    }
}

impl Program {
    pub(crate) fn function(&self, f: &mut Formatter<'_>, function: &Function) -> fmt::Result {
        write!(f, "fn {}", function.name)?;
        f.write_str(&self.type_parameters(&function.type_parameters, &function.needs))?;
        f.write_str("(")?;
        let code = self.code(&function.body);
        f.write_str(&code.parameters(&function.body.parameters))?;
        write!(f, "){} ", After(&function.body.effects))?;
        code.write(f, function.body.value, 0)?;
        f.write_str("\n")
    }

    pub(crate) fn test(&self, f: &mut Formatter<'_>, test: &Test) -> fmt::Result {
        write!(f, "test {}: {} ", test.module, test.name)?;
        self.code(&test.body).write(f, test.body.value, 0)?;
        f.write_str("\n")
    }

    /// The name of a value outside of functions.
    fn value(&self, id: ItemId) -> String {
        let mut functions = self.functions.iter();
        let function = functions.find(|function| function.id == id);
        function.map_or_else(|| "?".to_owned(), |function| function.name.clone())
    }

    fn code<'program>(&'program self, body: &'program Body) -> Code<'program> {
        Code {
            program: self,
            body,
        }
    }
}

/// The code of one function or test.
struct Code<'program> {
    program: &'program Program,
    body: &'program Body,
}

impl Code<'_> {
    /// Writes an expression. Its further lines start with `depth` steps of space.
    fn write(&self, f: &mut Formatter<'_>, id: ExprId, depth: usize) -> fmt::Result {
        match &self.body.expressions[id] {
            Expr::Literal(literal) => write!(f, "{literal}"),
            Expr::Variable(id) => write!(f, "{id:?}"),
            Expr::Block { steps, value } => self.block(f, steps, *value, depth),
            Expr::Match { value, arms } => self.arms(f, *value, arms, depth),
            Expr::Call { .. }
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::BuiltIn { .. } => self.named(f, id, depth),
            Expr::Closure {
                parameters,
                effects,
                value,
            } => {
                write!(f, "fn({}){} ", self.parameters(parameters), After(effects))?;
                self.write(f, *value, depth)
            }
            Expr::Tuple(parts) => self.call(f, "", parts, depth),
            Expr::Create {
                ty,
                variant,
                fields,
            } => {
                let variant = variant.iter().map(|variant| format!(".{variant}"));
                write!(f, "{ty}{}", variant.collect::<String>())?;
                self.fields(f, fields, depth)
            }
            Expr::Array { ty, elements } => {
                write!(f, "{ty}")?;
                self.list(f, elements, None, depth)
            }
            Expr::List { ty, elements, rest } => {
                write!(f, "{ty}")?;
                self.list(f, elements, *rest, depth)
            }
            Expr::Wrap { ty, value } => self.call(f, &ty.to_string(), &[*value], depth),
            Expr::Element { value, position } => self.part(f, *value, &position.to_string(), depth),
            Expr::Field { value, name } => self.part(f, *value, name, depth),
            Expr::Arithmetic { .. } | Expr::Negate { .. } | Expr::Compare { .. } => {
                self.calculation(f, id, depth)
            }
            Expr::Not(operand) => self.call(f, "not", &[*operand], depth),
            Expr::Text { ty, value } => self.call(f, &format!("{ty}.text"), &[*value], depth),
            Expr::Join(parts) => self.call(f, "join", parts, depth),
            Expr::Perform { .. } | Expr::Try { .. } | Expr::Handle { .. } | Expr::Resume(_) => {
                self.effect(f, id, depth)
            }
            Expr::Defer { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Return(_) => self.control(f, id, depth),
            Expr::Panic(message) => self.call(f, "panic!", &[*message], depth),
        }
    }

    /// Assignments, loops, `defer`, and what leaves code.
    fn control(&self, f: &mut Formatter<'_>, id: ExprId, depth: usize) -> fmt::Result {
        let expr = &self.body.expressions[id];
        if let Expr::Defer { value, stopped } = expr {
            write!(f, "defer{stopped} ")?;
            self.write(f, *value, depth)?;
        }
        if let Expr::Assign { variable, value } = expr {
            write!(f, "{variable:?} = ")?;
            self.write(f, *value, depth)?;
        }
        if let Expr::Loop { id, body } = expr {
            write!(f, "loop{} ", id.0)?;
            self.write(f, *body, depth)?;
        }
        if let Expr::Break(id) = expr {
            write!(f, "break loop{}", id.0)?;
        }
        if let Expr::Continue(id) = expr {
            write!(f, "continue loop{}", id.0)?;
        }
        if let Expr::Return(value) = expr {
            f.write_str("return ")?;
            self.write(f, *value, depth)?;
        }
        Ok(())
    }

    /// Calls, and what is declared outside of the code.
    fn named(&self, f: &mut Formatter<'_>, id: ExprId, depth: usize) -> fmt::Result {
        let expr = &self.body.expressions[id];
        if let Expr::Function(used) = expr {
            f.write_str(&self.program.used(used))?;
        }
        if let Expr::Value(value) = expr {
            f.write_str(&self.program.value(*value))?;
        }
        if let Expr::Call {
            used,
            arguments,
            effects,
        } = expr
        {
            self.call(f, &self.program.used(used), arguments, depth)?;
            handlers(f, effects)?;
        }
        if let Expr::Apply {
            function,
            arguments,
            effects,
        } = expr
        {
            self.write(f, *function, depth)?;
            self.call(f, "", arguments, depth)?;
            handlers(f, effects)?;
        }
        if let Expr::BuiltIn {
            function,
            arguments,
            effects,
        } = expr
        {
            self.call(f, &function.name(), arguments, depth)?;
            handlers(f, effects)?;
        }
        Ok(())
    }

    fn effect(&self, f: &mut Formatter<'_>, id: ExprId, depth: usize) -> fmt::Result {
        let expr = &self.body.expressions[id];
        if let Expr::Perform {
            operation,
            types,
            evidence,
            arguments,
            effects,
        } = expr
        {
            f.write_str("perform ")?;
            for effect in effects.row.parts() {
                write!(f, "{effect}.")?;
            }
            let evidence = self.program.all_evidence(evidence);
            let operation = format!("{operation}{}{evidence}", TypeArguments(types));
            self.call(f, &operation, arguments, depth)?;
            handlers(f, effects)?;
        }
        if let Expr::Try { handler, value } = expr {
            write!(f, "try {} ", self.variable(*handler))?;
            self.write(f, *value, depth)?;
        }
        if let Expr::Resume(value) = expr {
            self.call(f, "resume", &[*value], depth)?;
        }
        if let Expr::Handle {
            handlers,
            value,
            on_return,
            result: _,
        } = expr
        {
            f.write_str("handle ")?;
            self.write(f, *value, depth)?;
            f.write_str(" {")?;
            for Handler { variable, clauses } in handlers {
                new_line(f, depth + 1)?;
                f.write_str(&self.variable(*variable))?;
                for clause in clauses {
                    new_line(f, depth + 2)?;
                    let parameters = self.parameters(&clause.parameters);
                    write!(f, "{}({parameters}) => ", clause_head(clause))?;
                    self.write(f, clause.value, depth + 2)?;
                }
            }
            if let Some(Return { parameter, value }) = on_return {
                new_line(f, depth + 1)?;
                write!(f, "return {} => ", self.variable(*parameter))?;
                self.write(f, *value, depth + 1)?;
            }
            new_line(f, depth)?;
            f.write_str("}")?;
        }
        Ok(())
    }

    fn calculation(&self, f: &mut Formatter<'_>, id: ExprId, depth: usize) -> fmt::Result {
        let expr = &self.body.expressions[id];
        if let Expr::Arithmetic {
            operator,
            ty,
            left,
            right,
            ..
        } = expr
        {
            write!(f, "{}.", ty.name())?;
            self.call(f, operator.name(), &[*left, *right], depth)?;
        }
        if let Expr::Negate { ty, operand, .. } = expr {
            write!(f, "{}.", ty.name())?;
            self.call(f, "negate", &[*operand], depth)?;
        }
        if let Expr::Compare {
            operator,
            ty,
            left,
            right,
        } = expr
        {
            let name = format!("{ty}.{}", operator.name());
            self.call(f, &name, &[*left, *right], depth)?;
        }
        Ok(())
    }

    fn block(
        &self,
        f: &mut Formatter<'_>,
        steps: &[Step],
        value: ExprId,
        depth: usize,
    ) -> fmt::Result {
        f.write_str("{")?;
        for step in steps {
            new_line(f, depth + 1)?;
            if self.body.patterns[step.pattern] != Pattern::Any {
                write!(f, "let {} = ", self.pattern(step.pattern))?;
            }
            self.write(f, step.value, depth + 1)?;
        }
        new_line(f, depth + 1)?;
        self.write(f, value, depth + 1)?;
        new_line(f, depth)?;
        f.write_str("}")
    }

    fn arms(
        &self,
        f: &mut Formatter<'_>,
        value: ExprId,
        arms: &[Arm],
        depth: usize,
    ) -> fmt::Result {
        f.write_str("match ")?;
        self.write(f, value, depth)?;
        f.write_str(" {")?;
        for arm in arms {
            new_line(f, depth + 1)?;
            f.write_str(&self.pattern(arm.pattern))?;
            if let Some(condition) = arm.condition {
                f.write_str(" if ")?;
                self.write(f, condition, depth + 1)?;
            }
            f.write_str(" => ")?;
            self.write(f, arm.value, depth + 1)?;
        }
        new_line(f, depth)?;
        f.write_str("}")
    }

    fn part(&self, f: &mut Formatter<'_>, value: ExprId, name: &str, depth: usize) -> fmt::Result {
        self.write(f, value, depth)?;
        write!(f, ".{name}")
    }

    fn fields(&self, f: &mut Formatter<'_>, fields: &[Field], depth: usize) -> fmt::Result {
        f.write_str(" {")?;
        for (position, field) in fields.iter().enumerate() {
            let separator = if position == 0 { " " } else { ", " };
            write!(f, "{separator}{}: ", field.name)?;
            self.write(f, field.value, depth)?;
        }
        f.write_str(" }")
    }

    fn list(
        &self,
        f: &mut Formatter<'_>,
        elements: &[ExprId],
        rest: Option<ExprId>,
        depth: usize,
    ) -> fmt::Result {
        self.call(f, ".of", elements, depth)?;
        match rest {
            Some(rest) => self.call(f, ".before", &[rest], depth),
            None => Ok(()),
        }
    }

    fn parameters(&self, ids: &[VariableId]) -> String {
        let parameters: Vec<_> = ids.iter().map(|id| self.variable(*id)).collect();
        parameters.join(", ")
    }

    /// A variable where it is declared.
    fn variable(&self, id: VariableId) -> String {
        let variable = &self.body.variables[id];
        let mutable = if variable.is_mutable { "mut " } else { "" };
        format!("{mutable}{id:?} {}: {}", variable.name, variable.ty)
    }

    fn pattern(&self, id: PatternId) -> String {
        match &self.body.patterns[id] {
            Pattern::Any => "_".to_owned(),
            Pattern::Variable(variable, None) => self.variable(*variable),
            Pattern::Variable(variable, Some(inner)) => {
                format!("{} @ {}", self.variable(*variable), self.pattern(*inner))
            }
            Pattern::Literal(literal) => literal.to_string(),
            Pattern::Tuple(parts) => format!("({})", self.patterns(parts, ", ")),
            Pattern::Array { elements, length } => {
                let more = match length {
                    Length::Same => "",
                    Length::SameOrMore if elements.is_empty() => "..",
                    Length::SameOrMore => ", ..",
                };
                format!("[{}{more}]", self.patterns(elements, ", "))
            }
            Pattern::Fields { variant, fields } => {
                let fields = fields.iter();
                let fields =
                    fields.map(|field| format!("{}: {}", field.name, self.pattern(field.pattern)));
                let fields: Vec<_> = fields.collect();
                let variant = variant.as_deref().unwrap_or_default();
                format!("{variant}{{{}}}", fields.join(", "))
            }
            Pattern::Wrapped(inner) => format!("wrapped({})", self.pattern(*inner)),
            Pattern::Or(alternatives) => format!("({})", self.patterns(alternatives, " | ")),
        }
    }

    fn patterns(&self, ids: &[PatternId], separator: &str) -> String {
        let patterns: Vec<_> = ids.iter().map(|id| self.pattern(*id)).collect();
        patterns.join(separator)
    }

    fn call(
        &self,
        f: &mut Formatter<'_>,
        name: &str,
        arguments: &[ExprId],
        depth: usize,
    ) -> fmt::Result {
        write!(f, "{name}(")?;
        for (position, argument) in arguments.iter().enumerate() {
            if position > 0 {
                f.write_str(", ")?;
            }
            self.write(f, *argument, depth)?;
        }
        f.write_str(")")
    }
}

/// ` with #2`, or nothing if the handlers come from the caller.
fn handlers(f: &mut Formatter<'_>, effects: &Effects) -> fmt::Result {
    for (position, handler) in effects.handlers.iter().enumerate() {
        let separator = if position == 0 { " with" } else { "," };
        write!(f, "{separator} {handler:?}")?;
    }
    Ok(())
}

fn new_line(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    write!(f, "\n{}", "  ".repeat(depth))
}

impl Display for Literal {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(value, ty) => write!(f, "{value}{}", ty.name()),
            Self::Float(digits, ty) => write!(f, "{digits}{}", ty.name()),
            Self::Char(value) => write!(f, "{value:?}"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::String(text) => write!(f, "{text:?}"),
            Self::Unit => f.write_str("()"),
        }
    }
}

impl Arithmetic {
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "subtract",
            Self::Multiply => "multiply",
            Self::Divide => "divide",
            Self::Remainder => "remainder",
        }
    }
}

impl Comparison {
    fn name(self) -> &'static str {
        match self {
            Self::Equal => "equal",
            Self::NotEqual => "not_equal",
            Self::Less => "less",
            Self::LessOrEqual => "less_or_equal",
            Self::Greater => "greater",
            Self::GreaterOrEqual => "greater_or_equal",
        }
    }
}

/// The name of the operation of a clause, with its type parameters and evidence (EFF-02).
fn clause_head(clause: &Clause) -> String {
    let mut head = clause.operation.clone();
    if !clause.type_parameters.is_empty() {
        head = format!("{head}[{}]", clause.type_parameters.join(", "));
    }
    if !clause.evidence.is_empty() {
        let evidence = clause
            .evidence
            .iter()
            .map(|position| format!("#{position}"));
        head = format!("{head} by {{{}}}", evidence.collect::<Vec<_>>().join(", "));
    }
    head
}

#[cfg(test)]
mod tests {
    use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};

    use crate::{
        Arithmetic, Body, Expr, Function, Holds, Integer, Number, Pattern, Places, Program, Step,
        Ty, Variable,
    };

    #[test]
    fn functions_are_readable() {
        let mut variables = Arena::default();
        let mut variable = |name: &str| {
            let name = name.to_owned();
            let ty = Ty::Integer(Integer::I32);
            variables.alloc(Variable {
                name,
                ty,
                is_mutable: false,
                holds: Holds::Value,
            })
        };
        let (x, double) = (variable("x"), variable("double"));
        let mut expressions = Arena::default();
        let left = expressions.alloc(Expr::Variable(x));
        let sum = expressions.alloc(Expr::Arithmetic {
            operator: Arithmetic::Add,
            ty: Number::Integer(Integer::I32),
            left,
            right: left,
            place: None,
        });
        let result = expressions.alloc(Expr::Variable(double));
        let mut patterns = Arena::default();
        let step = Step {
            pattern: patterns.alloc(Pattern::Variable(double, None)),
            value: sum,
        };
        let value = expressions.alloc(Expr::Block {
            steps: [step].into(),
            value: result,
        });
        let function = Function {
            id: ItemId {
                file: SourceFiles::default().add("main.ast", ""),
                name: SymbolTable::default().intern("f"),
                earlier_duplicates: 0,
            },
            name: "f".to_owned(),
            type_parameters: Vec::new(),
            outer: 0,
            needs: Vec::new(),
            fixed: Vec::new(),
            body: Body {
                expressions,
                patterns,
                variables,
                parameters: vec![x],
                effects: Ty::pure(),
                value,
                places: Places::default(),
            },
        };
        let program = Program {
            functions: vec![function],
            ..Program::default()
        };
        assert_eq!(
            program.to_string(),
            "fn f(#0 x: i32) {\n  let #1 double: i32 = i32.add(#0, #0)\n  #1\n}\n"
        );
    }
}
