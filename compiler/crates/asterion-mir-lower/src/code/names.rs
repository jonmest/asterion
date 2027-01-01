//! What a debugger shows of the program (PRG-76), noted while the program is lowered: the variables
//! of each function and their types.

use asterion_abi::RuntimeFunction;
use asterion_core::{Definition, Expr, ExprId, FieldType, Place, Ty, VariableId};
use asterion_mir::names::{Form, Held, NamedField, NamedFunction, NamedType, NamedVariant};
use asterion_mir::names::{Names, Role, TypeId, Variable};
use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Local, LocalId, SiteId, Statement, Value,
};
use asterion_mir::{Holds, Taken};
use asterion_span::{FileId, UnorderedMap};

use crate::code::function::{Lowering, Valued};
use crate::context::Context;
use crate::problem::{Lowered, Problem};
use crate::types;

/// The most types that are described. A type that holds a larger one of itself without end, such as
/// `type Nested[T] = End | More(Nested[(T, T)])`, has more.
const MOST_TYPES: usize = 20_000;

/// What is known so far.
#[derive(Default)]
pub(crate) struct Naming {
    names: Names,
    known: UnorderedMap<Ty, TypeId>,
    /// The path that the file of the function that is lowered was read from.
    pub(crate) path: String,
}

/// Where the files of a program are, for a debugger.
#[derive(Clone, Copy)]
pub struct Paths<'files> {
    /// The folder that the paths start from.
    pub folder: &'files str,
    /// The path of a file.
    pub of: &'files dyn Fn(FileId) -> Option<String>,
}

impl Naming {
    pub(crate) fn new(folder: &str) -> Self {
        let mut naming = Self::default();
        folder.clone_into(&mut naming.names.folder);
        naming
    }

    pub(crate) fn finish(self) -> Names {
        self.names
    }
}

/// Adds the functions for the debugger itself. The code of the program calls none of them.
pub(crate) fn add_functions(context: &mut Context<'_>) -> Lowered<()> {
    let stop = add_function(context, "stop after a panic", Value::Number(0))?;
    context.naming()?.names.panicked = Some(stop);
    let tasks = Value::Runtime(RuntimeFunction::DebuggerTasks, Vec::new());
    add_function(context, "list of tasks", tasks)?;
    Ok(())
}

/// Adds a function that gives back a value.
fn add_function(context: &mut Context<'_>, name: &str, value: Value) -> Lowered<FunctionId> {
    let id = context.reserve()?;
    // The value is a number to the counts, because the debugger never lets go of an object.
    let result = Local {
        name: "result".to_owned(),
        class: Class::Number,
        site: None,
        holds: Holds::Value,
    };
    let body = vec![
        Statement::Let(LocalId(0), value),
        Statement::Return(LocalId(0)),
    ];
    context.define(
        id,
        Function {
            name: name.to_owned(),
            convention: Convention::Entry,
            parameters: Vec::new(),
            taken: Taken::NOTHING,
            further: Vec::new(),
            locals: vec![result],
            body: Block(body),
        },
    )?;
    Ok(id)
}

/// A variable that has a value, and the local with it.
pub(crate) struct Bound {
    variable: VariableId,
    local: LocalId,
    held: Held,
}

impl Lowering<'_, '_> {
    /// Whether the program is for a debugger, and the variable is one that a person wrote.
    fn is_shown(&self, variable: VariableId) -> bool {
        let declared = &self.body.variables[variable];
        let is_written = declared
            .name
            .starts_with(|first: char| first.is_ascii_lowercase());
        let is_value = !matches!(declared.ty, Ty::Effect { .. } | Ty::Row(_));
        self.context.naming.is_some() && self.start.is_some() && is_written && is_value
    }

    /// For a debugger, a variable has a local that nothing else has, so that its value stays until
    /// the block of the variable ends. Gives back the local.
    pub(crate) fn own_local(&mut self, variable: VariableId, local: LocalId) -> Lowered<LocalId> {
        if !self.is_shown(variable) {
            return Ok(local);
        }
        let declared = &self.body.variables[variable];
        let (name, ty) = (declared.name.clone(), declared.ty.clone());
        self.assign(&name, ty, Value::Copy(local))?.local()
    }

    /// For a debugger, a variable at the end of a block has code of its own, so that a step stops at
    /// its line. Gives back the local with the value.
    pub(crate) fn last_of_block(&mut self, id: ExprId, value: Valued) -> Lowered<Valued> {
        let is_variable = matches!(self.body.expressions[id], Expr::Variable(_));
        if self.context.naming.is_none() || !is_variable {
            return Ok(value);
        }
        self.at_code(id, |this| {
            let local = value.local()?;
            this.assign("result", value.ty, Value::Copy(local))
        })
    }

    /// The place of the code that computes a value, which names its type if the value is a new
    /// object, for the profile of the memory (PRG-57).
    pub(crate) fn place_of_new(&mut self, ty: &Ty, value: &Value) -> Option<SiteId> {
        let is_typed = matches!(value, Value::New { .. } | Value::Array(_))
            || matches!((value, ty), (Value::Runtime(..), Ty::Array(_)));
        if is_typed {
            return self.context.sites.making(&ty.to_string(), self.at);
        }
        if matches!(value, Value::Closure(..)) {
            return self.context.sites.making("function", self.at);
        }
        self.at
    }

    /// `()`, which also a block without a value has. For a debugger, it is in no line, because a step
    /// would go from the end of a block back to where that starts.
    pub(crate) fn unit_value(&mut self) -> Lowered<Valued> {
        let around = self.at;
        if self.context.naming.is_some() {
            self.at = None;
        }
        let value = self.unit();
        self.at = around;
        value
    }

    /// For a debugger, code that runs at the start of a function is not in the line that needs it.
    pub(crate) fn forget_places(&mut self, statements: &[Statement]) {
        if self.context.naming.is_none() {
            return;
        }
        for statement in statements {
            let Statement::Let(LocalId(local), _) = statement else {
                continue;
            };
            let position = usize::try_from(*local).ok();
            if let Some(local) = position.and_then(|position| self.locals.get_mut(position)) {
                local.site = None;
            }
        }
    }

    /// Notes for a debugger that the variable has its value in a local.
    pub(crate) fn note_variable(&mut self, variable: VariableId, local: LocalId) {
        if self.is_shown(variable) {
            let held = if self.is_cell(variable) {
                Held::InCell
            } else {
                Held::Directly
            };
            self.bound.push(Bound {
                variable,
                local,
                held,
            });
        }
    }

    /// Notes for a debugger what the function with this number is, once its code is lowered.
    pub(crate) fn note_function(&mut self, id: FunctionId, parameters: &[LocalId]) -> Lowered<()> {
        let start = self.start.take();
        let start = start.filter(|_| self.context.naming.is_some());
        let Some(Place { function, line, .. }) = start else {
            return Ok(());
        };
        let result = self.gives.take().filter(|ty| *ty != Ty::Never);
        let result = result.map(|ty| self.context.named_type(&ty)).transpose()?;
        let mut variables = Vec::new();
        for bound in &self.bound {
            let declared = &self.body.variables[bound.variable];
            let is_own = self.body.parameters.contains(&bound.variable);
            let role = if is_own || parameters.contains(&bound.local) {
                Role::Parameter
            } else {
                Role::Inside
            };
            variables.push(Variable {
                name: declared.name.clone(),
                ty: self.context.named_type(&declared.ty)?,
                local: bound.local,
                held: bound.held,
                role,
            });
        }
        if let Some(naming) = &mut self.context.naming {
            let named = NamedFunction {
                name: function,
                path: naming.path.clone(),
                line,
                result,
                variables,
            };
            naming.names.functions.insert(id, named);
        }
        Ok(())
    }
}

/// What the type parameters of a declaration stand for.
#[derive(Clone, Copy)]
struct Given<'types> {
    parameters: &'types [String],
    arguments: &'types [Ty],
}

impl Context<'_> {
    /// The description of a type, which the program has once.
    fn named_type(&mut self, ty: &Ty) -> Lowered<TypeId> {
        let naming = self.naming()?;
        if let Some(known) = naming.known.get(ty) {
            return Ok(*known);
        }
        let position = naming.names.types.len();
        let id = TypeId(u32::try_from(position).map_err(|_| Problem::Broken("many types"))?);
        naming.known.insert(ty.clone(), id);
        // The type is there before what it holds, which can be the type itself.
        naming.names.types.push(NamedType {
            name: ty.to_string(),
            form: Form::Unknown,
        });
        if position < MOST_TYPES {
            let form = self.form(ty)?;
            if let Some(described) = self.naming()?.names.types.get_mut(position) {
                described.form = form;
            }
        }
        Ok(id)
    }

    fn naming(&mut self) -> Lowered<&mut Naming> {
        let naming = self.naming.as_mut();
        naming.ok_or(Problem::Broken("names in a program without a debugger"))
    }

    fn form(&mut self, ty: &Ty) -> Lowered<Form> {
        Ok(match ty {
            Ty::Integer(integer) => Form::Number(types::integer_type(*integer)),
            Ty::Float(float) => {
                Form::Number(types::number_type(asterion_core::Number::Float(*float)))
            }
            Ty::Char => Form::Char,
            Ty::Bool => Form::Bool,
            Ty::String => Form::Text,
            Ty::Unit => Form::Unit,
            Ty::Array(element) => Form::Array(self.named_type(element)?),
            Ty::Tuple(parts) => {
                let mut fields = Vec::new();
                for (position, part) in parts.iter().enumerate() {
                    fields.push(NamedField {
                        name: position.to_string(),
                        ty: self.named_type(part)?,
                    });
                }
                Form::Record(fields)
            }
            Ty::Function { .. } => Form::Function,
            Ty::Named { id, arguments, .. } => {
                let declaration = self.declaration(*id)?;
                let given = Given {
                    parameters: &declaration.type_parameters,
                    arguments,
                };
                match &declaration.definition {
                    Definition::Record(fields) => Form::Record(self.named_fields(fields, given)?),
                    Definition::Sum(variants) => {
                        let mut named = Vec::new();
                        for variant in variants {
                            named.push(NamedVariant {
                                name: variant.name.clone(),
                                fields: self.named_fields(&variant.fields, given)?,
                            });
                        }
                        Form::Variants(named)
                    }
                    Definition::Wrapper(inner) => {
                        let inner = self.declared(inner, given.parameters, given.arguments)?;
                        Form::Wrapper(self.named_type(&inner)?)
                    }
                }
            }
            Ty::Never | Ty::Parameter(_) | Ty::Associated(_) | Ty::Row(_) | Ty::Effect { .. } => {
                Form::Unknown
            }
        })
    }

    fn named_fields(&mut self, fields: &[FieldType], given: Given<'_>) -> Lowered<Vec<NamedField>> {
        let mut named = Vec::new();
        for field in fields {
            let ty = self.declared(&field.ty, given.parameters, given.arguments)?;
            // A field without a name is called `_0` in Core.
            let name = field.name.strip_prefix('_').unwrap_or(&field.name);
            named.push(NamedField {
                name: name.to_owned(),
                ty: self.named_type(&ty)?,
            });
        }
        Ok(named)
    }
}
