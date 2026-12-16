//! Core as text, to read it and to test what creates it.

use std::fmt::{self, Display, Formatter};

use asterion_span::ItemId;

use crate::tree::{Arithmetic, Body, Comparison, Expr, ExprId, Literal, Pattern, Program, Step};

impl Display for Program {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for function in &self.functions {
            write!(f, "fn {}(", function.name)?;
            let code = self.code(&function.body);
            for (position, id) in function.body.parameters.iter().enumerate() {
                let variable = &function.body.variables[*id];
                let separator = if position == 0 { "" } else { ", " };
                write!(f, "{separator}{id:?} {}: {}", variable.name, variable.ty)?;
            }
            f.write_str(") ")?;
            code.write(f, function.body.value, 0)?;
            f.write_str("\n")?;
        }
        for test in &self.tests {
            write!(f, "test {}: {} ", test.module, test.name)?;
            self.code(&test.body).write(f, test.body.value, 0)?;
            f.write_str("\n")?;
        }
        Ok(())
    }
}

impl Program {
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
            Expr::Match { value, arms } => {
                f.write_str("match ")?;
                self.write(f, *value, depth)?;
                f.write_str(" {")?;
                for arm in arms {
                    new_line(f, depth + 1)?;
                    let Pattern::Bool(pattern) = arm.pattern;
                    write!(f, "{pattern} => ")?;
                    self.write(f, arm.value, depth + 1)?;
                }
                new_line(f, depth)?;
                f.write_str("}")
            }
            Expr::Call {
                function,
                arguments,
            } => self.call(f, self.name(*function), arguments, depth),
            Expr::Arithmetic {
                operator,
                ty,
                left,
                right,
            } => {
                let name = format!("{}.{}", ty.name(), operator.name());
                self.call(f, &name, &[*left, *right], depth)
            }
            Expr::Negate { ty, operand } => {
                self.call(f, &format!("{}.negate", ty.name()), &[*operand], depth)
            }
            Expr::Compare {
                operator,
                left,
                right,
            } => self.call(f, operator.name(), &[*left, *right], depth),
            Expr::Not(operand) => self.call(f, "not", &[*operand], depth),
            Expr::Panic(message) => self.call(f, "panic!", &[*message], depth),
        }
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
            if let Some(id) = step.variable {
                let variable = &self.body.variables[id];
                write!(f, "let {id:?} {}: {} = ", variable.name, variable.ty)?;
            }
            self.write(f, step.value, depth + 1)?;
        }
        new_line(f, depth + 1)?;
        self.write(f, value, depth + 1)?;
        new_line(f, depth)?;
        f.write_str("}")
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

    fn name(&self, function: ItemId) -> &str {
        let mut functions = self.program.functions.iter();
        let found = functions.find(|other| other.id == function);
        found.map_or("?", |function| &function.name)
    }
}

fn new_line(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    write!(f, "\n{}", "  ".repeat(depth))
}

impl Display for Literal {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(value, ty) => write!(f, "{value}{}", ty.name()),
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

#[cfg(test)]
mod tests {
    use asterion_span::{Arena, ItemId, SourceFiles, SymbolTable};

    use crate::{Arithmetic, Body, Expr, Function, Integer, Program, Step, Ty, Variable};

    #[test]
    fn functions_are_readable() {
        let mut variables = Arena::default();
        let mut variable = |name: &str| {
            let name = name.to_owned();
            let ty = Ty::Integer(Integer::I32);
            variables.alloc(Variable { name, ty })
        };
        let (x, double) = (variable("x"), variable("double"));
        let mut expressions = Arena::default();
        let left = expressions.alloc(Expr::Variable(x));
        let sum = expressions.alloc(Expr::Arithmetic {
            operator: Arithmetic::Add,
            ty: Integer::I32,
            left,
            right: left,
        });
        let result = expressions.alloc(Expr::Variable(double));
        let step = Step {
            variable: Some(double),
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
            body: Body {
                expressions,
                variables,
                parameters: vec![x],
                value,
            },
        };
        let program = Program {
            functions: vec![function],
            tests: Vec::new(),
        };
        assert_eq!(
            program.to_string(),
            "fn f(#0 x: i32) {\n  let #1 double: i32 = i32.add(#0, #0)\n  #1\n}\n"
        );
    }
}
