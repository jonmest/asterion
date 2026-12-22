//! Functions that show a value as text, for the message of a failure that ends a test (MOD-23).
//! The text is that of the JavaScript target: records with the names of their fields, variants with
//! their names, tuples in parentheses, and text in quotes.

use std::mem;

use asterion_abi::RuntimeFunction;
use asterion_core::{Number, Ty};

use crate::context::Context;
use crate::problem::{Feature, Lowered, Problem};
use crate::types::{self, TypeScope};
use asterion_mir::Value;
use asterion_mir::{Block, Class, Convention, Function, FunctionId, Local, LocalId, Statement};

/// The function that shows the values of a type.
#[derive(Debug, Clone)]
pub(crate) struct Shown {
    /// The type.
    pub(crate) ty: Ty,
    /// The function: it borrows a value and gives back new text.
    pub(crate) function: FunctionId,
}

/// The locals and statements of a function that shows values.
#[derive(Default)]
pub(super) struct Code {
    pub(super) locals: Vec<Local>,
    pub(super) statements: Vec<Statement>,
}

impl Code {
    /// A new local with a value.
    pub(super) fn assign(&mut self, class: Class, value: Value) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_large())?);
        self.locals.push(Local {
            name: "shown".to_owned(),
            class,
            site: None,
        });
        self.statements.push(Statement::Let(id, value));
        Ok(id)
    }

    /// A local for text that each case of a choice sets.
    pub(super) fn declare(&mut self) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_large())?);
        self.locals.push(Local {
            name: "shown".to_owned(),
            class: Class::Object,
            site: None,
        });
        self.statements.push(Statement::Declare(id));
        Ok(id)
    }

    /// Two texts after each other, as new text.
    pub(super) fn join(&mut self, left: LocalId, right: LocalId) -> Lowered<LocalId> {
        let joined = Value::Runtime(RuntimeFunction::TextJoin, vec![left, right]);
        self.assign(Class::Object, joined)
    }
}

impl Context<'_> {
    /// The function that shows the values of a type, which is made the first time.
    pub(crate) fn show(&mut self, ty: &Ty) -> Lowered<FunctionId> {
        if let Some(found) = self.shown.iter().find(|shown| shown.ty == *ty) {
            return Ok(found.function);
        }
        let function = self.reserve()?;
        self.shown.push(Shown {
            ty: ty.clone(),
            function,
        });
        let mut code = Code::default();
        let class = self.class(ty, &TypeScope::default())?;
        code.locals.push(Local {
            name: "value".to_owned(),
            class,
            site: None,
        });
        let text = self.show_value(&mut code, ty, LocalId(0))?;
        code.statements.push(Statement::Return(text));
        self.define(
            function,
            Function {
                name: format!("show {ty}"),
                convention: Convention::Code,
                parameters: vec![LocalId(0)],
                locals: code.locals,
                body: Block(code.statements),
            },
        )?;
        Ok(function)
    }

    /// Adds code that shows the value in `value` to `code`, and gives back the local with the text.
    pub(super) fn show_value(
        &mut self,
        code: &mut Code,
        ty: &Ty,
        value: LocalId,
    ) -> Lowered<LocalId> {
        let runtime = |function, arguments| Value::Runtime(function, arguments);
        match ty {
            Ty::Integer(integer) => {
                let number = types::integer_type(*integer).code();
                let number = code.assign(Class::Number, Value::Number(number))?;
                code.assign(
                    Class::Object,
                    runtime(RuntimeFunction::IntegerText, vec![value, number]),
                )
            }
            Ty::Bool => self.show_bool(code, value),
            Ty::Unit => self.text_in(code, "()"),
            Ty::Never => self.text_in(code, ""),
            Ty::Function { .. } => self.text_in(code, "a function"),
            Ty::String => code.assign(Class::Object, runtime(RuntimeFunction::Quote, vec![value])),
            Ty::Char => {
                let text = code.assign(
                    Class::Object,
                    runtime(RuntimeFunction::CharText, vec![value]),
                )?;
                code.assign(Class::Object, runtime(RuntimeFunction::Quote, vec![text]))
            }
            Ty::Tuple(parts) => {
                let fields: Vec<_> = (0..parts.len())
                    .map(|position| format!("_{position}"))
                    .collect();
                let typed = fields.iter().zip(parts.iter());
                let typed: Vec<_> = typed
                    .map(|(name, ty)| (name.as_str(), ty.clone()))
                    .collect();
                self.show_fields(code, value, &typed, "")
            }
            Ty::Named { .. } => self.show_named(code, ty, value),
            Ty::Float(float) => {
                let number = types::number_type(Number::Float(*float)).code();
                let number = code.assign(Class::Number, Value::Number(number))?;
                code.assign(
                    Class::Object,
                    runtime(RuntimeFunction::FloatShown, vec![value, number]),
                )
            }
            Ty::Array(element) => self.show_array(code, element, value),
            Ty::Parameter(_) | Ty::Associated(_) | Ty::Row(_) | Ty::Effect { .. } => {
                Err(Problem::Broken("a failure of a type that is not known"))
            }
        }
    }

    /// Static text, in a new local.
    pub(super) fn text_in(&mut self, code: &mut Code, text: &str) -> Lowered<LocalId> {
        let text = self.text(text)?;
        code.assign(Class::Object, Value::Static(text))
    }

    /// `true` or `false`.
    pub(super) fn show_bool(&mut self, code: &mut Code, value: LocalId) -> Lowered<LocalId> {
        let result = code.declare()?;
        let mut cases = Vec::new();
        for text in ["true", "false"] {
            let mut case = Code {
                locals: mem::take(&mut code.locals),
                statements: Vec::new(),
            };
            let text = self.text_in(&mut case, text)?;
            case.statements.push(Statement::Set(result, text));
            code.locals = case.locals;
            cases.push(Block(case.statements));
        }
        let [then, otherwise] = <[Block; 2]>::try_from(cases).map_err(|_| too_large())?;
        code.statements.push(Statement::If {
            condition: value,
            then,
            otherwise,
        });
        Ok(result)
    }

    /// Adds `, ` to the text in `text` if `condition` holds.
    pub(super) fn separate(
        &mut self,
        body: &mut Code,
        text: LocalId,
        condition: LocalId,
    ) -> Lowered<()> {
        let separator = self.text(", ")?;
        let mut later = Code {
            locals: mem::take(&mut body.locals),
            statements: Vec::new(),
        };
        let separated = later.assign(Class::Object, Value::Static(separator))?;
        let joined = later.join(text, separated)?;
        later.statements.push(Statement::Set(text, joined));
        body.locals = later.locals;
        body.statements.push(Statement::If {
            condition,
            then: Block(later.statements),
            otherwise: Block::default(),
        });
        Ok(())
    }
}

pub(super) fn too_large() -> Problem {
    Problem::NotYet(Feature::LargeObject)
}
