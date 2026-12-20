//! Functions that show a value as text, for the message of a failure that ends a test (MOD-23).
//! The text is that of the JavaScript target: records with the names of their fields, variants with
//! their names, tuples in parentheses, and text in quotes.

use std::mem;

use asterion_abi::{NumberType, RuntimeFunction};
use asterion_core::{Definition, FieldType, Number, Ty};

use crate::lower::context::{Context, Layout};
use crate::lower::types::{self, TypeScope};
use crate::problem::{Feature, Lowered, Problem};
use crate::tree::{
    Block, Class, Convention, Function, FunctionId, LabelId, Local, LocalId, Statement,
};
use crate::values::{Compared, Comparison, Operator, Value};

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
struct Code {
    locals: Vec<Local>,
    statements: Vec<Statement>,
}

impl Code {
    /// A new local with a value.
    fn assign(&mut self, class: Class, value: Value) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_large())?);
        self.locals.push(Local {
            name: "shown".to_owned(),
            class,
        });
        self.statements.push(Statement::Let(id, value));
        Ok(id)
    }

    /// A local for text that each case of a choice sets.
    fn declare(&mut self) -> Lowered<LocalId> {
        let id = LocalId(u32::try_from(self.locals.len()).map_err(|_| too_large())?);
        self.locals.push(Local {
            name: "shown".to_owned(),
            class: Class::Object,
        });
        self.statements.push(Statement::Declare(id));
        Ok(id)
    }

    /// Two texts after each other, as new text.
    fn join(&mut self, left: LocalId, right: LocalId) -> Lowered<LocalId> {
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
    fn show_value(&mut self, code: &mut Code, ty: &Ty, value: LocalId) -> Lowered<LocalId> {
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
    fn text_in(&mut self, code: &mut Code, text: &str) -> Lowered<LocalId> {
        let text = self.text(text)?;
        code.assign(Class::Object, Value::Static(text))
    }

    /// `true` or `false`.
    fn show_bool(&mut self, code: &mut Code, value: LocalId) -> Lowered<LocalId> {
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

    /// A record, or a variant of a sum type, or a value of an `opaque` type.
    fn show_named(&mut self, code: &mut Code, ty: &Ty, value: LocalId) -> Lowered<LocalId> {
        let Ty::Named {
            id,
            name,
            arguments,
        } = ty
        else {
            return Err(Problem::Broken("a named type that is not"));
        };
        let declaration = self.declaration(*id)?;
        match &declaration.definition {
            Definition::Wrapper(inner) => {
                let inner = self.declared(inner, &declaration.type_parameters, arguments)?;
                self.show_value(code, &inner, value)
            }
            Definition::Record(_) => {
                let layout = self.fields_of(ty, None)?;
                let fields = typed_fields(&layout)?;
                self.show_fields(code, value, &fields, "")
            }
            Definition::Sum(_) if name == "List" => self.show_list(code, ty, value),
            Definition::Sum(variants) => {
                let names: Vec<String> = variants
                    .iter()
                    .map(|variant| variant.name.clone())
                    .collect();
                self.show_variants(code, ty, value, &names)
            }
        }
    }

    /// Adds `, ` to the text in `text` if `condition` holds.
    fn separate(&mut self, body: &mut Code, text: LocalId, condition: LocalId) -> Lowered<()> {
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

    /// An array as `(a, b)`, as the JavaScript target shows it.
    fn show_array(&mut self, code: &mut Code, element: &Ty, value: LocalId) -> Lowered<LocalId> {
        let class = self.class(element, &TypeScope::default())?;
        let show = self.show(element)?;
        let open = self.text_in(code, "(")?;
        let first = code.assign(Class::Number, Value::Number(0))?;
        let one = code.assign(Class::Number, Value::Number(1))?;
        let length = code.assign(Class::Number, Value::Length(value))?;
        // The text and the position change while the loop runs: they start as copies.
        let text = code.assign(Class::Object, Value::Copy(open))?;
        let position = code.assign(Class::Number, Value::Copy(first))?;
        let label = LabelId(1);
        let compare = |operator, left, right| Value::Compare {
            operator,
            compared: Compared::Number(NumberType::Usize),
            left,
            right,
        };
        let mut round = Code {
            locals: mem::take(&mut code.locals),
            statements: Vec::new(),
        };
        let inside = round.assign(Class::Number, compare(Comparison::Less, position, length))?;
        let mut body = Code {
            locals: mem::take(&mut round.locals),
            statements: Vec::new(),
        };
        let is_later = body.assign(Class::Number, compare(Comparison::Greater, position, first))?;
        self.separate(&mut body, text, is_later)?;
        let item = body.assign(class, Value::Element(value, position))?;
        let shown = body.assign(Class::Object, Value::Call(show, vec![item]))?;
        let joined = body.join(text, shown)?;
        body.statements.push(Statement::Set(text, joined));
        let next = Value::Arithmetic {
            operator: Operator::Add,
            number: NumberType::Usize,
            left: position,
            right: one,
            place: None,
        };
        let next = body.assign(Class::Number, next)?;
        body.statements.push(Statement::Set(position, next));
        round.locals = body.locals;
        round.statements.push(Statement::If {
            condition: inside,
            then: Block(body.statements),
            otherwise: Block(vec![Statement::Break(label)]),
        });
        code.locals = round.locals;
        code.statements
            .push(Statement::Loop(label, Block(round.statements)));
        let close = self.text_in(code, ")")?;
        code.join(text, close)
    }

    /// A list as `[first]`, or `[first, ...]` if more follow, and `Empty` for none, as the
    /// JavaScript target shows it.
    fn show_list(&mut self, code: &mut Code, ty: &Ty, value: LocalId) -> Lowered<LocalId> {
        let result = code.declare()?;
        let tag = code.assign(Class::Number, Value::Tag(value))?;
        let link = self.fields_of(ty, Some("Link"))?;
        let link_tag = u64::from(link.tag);
        let fields = typed_fields(&link)?;
        let Some((_, head)) = fields.first() else {
            return Err(Problem::Broken("a list without a head"));
        };
        let mut cases = Vec::new();
        for name in ["Empty", "Link"] {
            let mut case = Code {
                locals: mem::take(&mut code.locals),
                statements: Vec::new(),
            };
            let text = if name == "Empty" {
                self.text_in(&mut case, "Empty")?
            } else {
                self.show_link(&mut case, head, value, link_tag)?
            };
            case.statements.push(Statement::Set(result, text));
            code.locals = case.locals;
            cases.push(Block(case.statements));
        }
        code.statements
            .push(Statement::Switch { value: tag, cases });
        Ok(result)
    }

    /// `[head]` or `[head, ...]`, for a list that has a head.
    fn show_link(
        &mut self,
        code: &mut Code,
        head: &Ty,
        value: LocalId,
        link_tag: u64,
    ) -> Lowered<LocalId> {
        let class = self.class(head, &TypeScope::default())?;
        let item = code.assign(class, Value::Field(value, 0))?;
        let show = self.show(head)?;
        let open = self.text_in(code, "[")?;
        let shown = code.assign(Class::Object, Value::Call(show, vec![item]))?;
        let text = code.join(open, shown)?;
        let tail = code.assign(Class::Object, Value::Field(value, 1))?;
        let tail_tag = code.assign(Class::Number, Value::Tag(tail))?;
        let link = code.assign(Class::Number, Value::Number(link_tag))?;
        let has_more = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Number(NumberType::Usize),
            left: tail_tag,
            right: link,
        };
        let has_more = code.assign(Class::Number, has_more)?;
        let result = code.declare()?;
        let mut cases = Vec::new();
        for ending in [", ...]", "]"] {
            let mut case = Code {
                locals: mem::take(&mut code.locals),
                statements: Vec::new(),
            };
            let end = self.text_in(&mut case, ending)?;
            let joined = case.join(text, end)?;
            case.statements.push(Statement::Set(result, joined));
            code.locals = case.locals;
            cases.push(Block(case.statements));
        }
        let [then, otherwise] = <[Block; 2]>::try_from(cases).map_err(|_| too_large())?;
        code.statements.push(Statement::If {
            condition: has_more,
            then,
            otherwise,
        });
        Ok(result)
    }

    /// The variant of a value of a sum type, with its fields.
    fn show_variants(
        &mut self,
        code: &mut Code,
        ty: &Ty,
        value: LocalId,
        names: &[String],
    ) -> Lowered<LocalId> {
        let result = code.declare()?;
        let tag = code.assign(Class::Number, Value::Tag(value))?;
        let mut cases = Vec::new();
        for name in names {
            let layout = self.fields_of(ty, Some(name))?;
            let fields = typed_fields(&layout)?;
            let mut case = Code {
                locals: mem::take(&mut code.locals),
                statements: Vec::new(),
            };
            let text = self.show_fields(&mut case, value, &fields, name)?;
            case.statements.push(Statement::Set(result, text));
            code.locals = case.locals;
            cases.push(Block(case.statements));
        }
        code.statements
            .push(Statement::Switch { value: tag, cases });
        Ok(result)
    }

    /// `Name(a, b)` for fields without names and tuples, `Name { a: 1 }` for fields with names,
    /// and `Name` without fields. Without a name, the first is `(a, b)` and the second `{ a: 1 }`.
    fn show_fields(
        &mut self,
        code: &mut Code,
        value: LocalId,
        fields: &[(&str, Ty)],
        name: &str,
    ) -> Lowered<LocalId> {
        let is_positional = fields.first().is_some_and(|(field, _)| *field == "_0");
        let (open, close) = match (is_positional, name.is_empty(), fields.is_empty()) {
            (_, true, true) => return self.text_in(code, "{}"),
            (_, false, true) => return self.text_in(code, name),
            (true, _, false) => (format!("{name}("), ")"),
            (false, true, false) => ("{ ".to_owned(), " }"),
            (false, false, false) => (format!("{name} {{ "), " }"),
        };
        let mut text = self.text_in(code, &open)?;
        for (position, (field, ty)) in fields.iter().enumerate() {
            let label = match (position, is_positional) {
                (0, true) => String::new(),
                (_, true) => ", ".to_owned(),
                (0, false) => format!("{field}: "),
                (_, false) => format!(", {field}: "),
            };
            if !label.is_empty() {
                let label = self.text_in(code, &label)?;
                text = code.join(text, label)?;
            }
            let class = self.class(ty, &TypeScope::default())?;
            let position = u32::try_from(position).map_err(|_| too_large())?;
            let part = code.assign(class, Value::Field(value, position))?;
            let show = self.show(ty)?;
            let shown = code.assign(Class::Object, Value::Call(show, vec![part]))?;
            text = code.join(text, shown)?;
        }
        let close = self.text_in(code, close)?;
        code.join(text, close)
    }
}

/// The names and types of the fields of a layout, in their order.
fn typed_fields<'layout>(layout: &'layout Layout<'_>) -> Lowered<Vec<(&'layout str, Ty)>> {
    let mut typed = Vec::new();
    for FieldType { name, .. } in layout.fields {
        let (_, ty) = layout.field(name)?;
        typed.push((name.as_str(), ty));
    }
    Ok(typed)
}

fn too_large() -> Problem {
    Problem::NotYet(Feature::LargeObject)
}
