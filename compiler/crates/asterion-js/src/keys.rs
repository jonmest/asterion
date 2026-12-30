//! Types as text.
//!
//! A function gets the handlers for its effects as one object, `$handlers`. The key is the effect
//! with its type arguments, such as `Fail[i32]`, because `Fail[i32]` and `Fail[String]` are
//! different effects (EFF-07). A generic function does not know what its type parameters stand for,
//! so if it needs one for a key, its caller passes the text along.

use std::slice;

use asterion_core::{Associated, BuiltIn, Expr, Program, Ty};
use asterion_span::{ItemId, UnorderedMap};

use crate::effects::hidden;
use crate::names::Names;
use crate::traits;
use crate::values;

/// The names of types in keys. Types in different modules can have the same name in Asterion.
#[derive(Debug, Default)]
pub(crate) struct Keys {
    types: UnorderedMap<ItemId, String>,
    traits: UnorderedMap<ItemId, String>,
}

/// A part of a key.
enum Part {
    Text(String),
    /// JavaScript code whose value is text.
    Code(String),
}

impl Keys {
    pub(crate) fn new(program: &Program) -> Self {
        let mut keys = Self {
            traits: traits::names(program),
            ..Self::default()
        };
        let mut names = Names::default();
        let functions = program.functions.iter().map(|function| &function.body);
        let tests = program.tests.iter().map(|test| &test.body);
        for body in functions.chain(tests) {
            let arguments = hidden::uses_in(body).flat_map(|used| used.types);
            let arguments = arguments.chain(hidden::performed_types(body));
            for ty in hidden::keys_in(body).chain(arguments) {
                keys.name_types(ty, &mut names);
            }
        }
        for implementation in &program.implementations {
            let uses = hidden::uses_of(implementation);
            let types = uses.iter().flat_map(|used| used.types);
            let chosen = implementation.types.iter().map(|chosen| &chosen.ty);
            let types = types.chain(chosen);
            for ty in types {
                keys.name_types(ty, &mut names);
            }
        }
        // The runtime provides handlers for the effects of tests and `main`.
        let mut functions = program.functions.iter();
        let start = program.main.as_ref().map(|start| start.function);
        let main = functions.find(|function| Some(function.id) == start);
        let main = main.map(|function| &function.body);
        let tests = program.tests.iter().map(|test| &test.body);
        for body in tests.chain(main) {
            keys.name_types(&body.effects, &mut names);
        }
        if let Some(id) = program.async_effect
            && uses_async_built_in(program)
        {
            let effect = Ty::Effect {
                id,
                name: "Async".to_owned(),
                arguments: Box::default(),
            };
            keys.name_types(&effect, &mut names);
        }
        keys
    }

    /// The quoted key for an unparameterized effect such as `std/async.Async`.
    pub(crate) fn effect_key(&self, id: ItemId) -> String {
        values::string(self.types.get(&id).map_or("", String::as_str))
    }

    fn name_types(&mut self, ty: &Ty, names: &mut Names) {
        if let Ty::Named { id, name, .. } | Ty::Effect { id, name, .. } = ty
            && self.types.get(id).is_none()
        {
            self.types.insert(*id, names.unique(name));
        }
        for part in ty.parts() {
            self.name_types(part, names);
        }
    }

    /// A type argument as JavaScript code. For effects, it is a list with the text of each.
    pub(crate) fn argument(&self, ty: &Ty) -> String {
        if let Ty::Row(effects) = ty {
            return format!("[{}]", self.effects(effects));
        }
        if let Ty::Parameter(name) = ty {
            return parameter(name);
        }
        self.text(ty)
    }

    /// The text of each effect.
    pub(crate) fn effects(&self, effects: &[Ty]) -> String {
        let effects = effects.iter().map(|effect| {
            if let Ty::Parameter(name) = effect {
                return format!("...{}", parameter(name));
            }
            self.text(effect)
        });
        effects.collect::<Vec<_>>().join(", ")
    }

    /// The text of a type, such as `"Fail[i32]"`, as JavaScript code.
    pub(crate) fn text(&self, ty: &Ty) -> String {
        let mut parts = Vec::new();
        self.write(ty, &mut parts);
        if let [Part::Code(code)] = &parts[..] {
            return code.clone();
        }
        let is_code = |part: &Part| matches!(part, Part::Code(_));
        let is_template = parts.iter().any(is_code);
        let parts = parts.into_iter().map(|part| match part {
            Part::Text(text) => text,
            Part::Code(code) => format!("${{{code}}}"),
        });
        let text: String = parts.collect();
        if is_template {
            // Names contain nothing that has a meaning in a template.
            format!("`{text}`")
        } else {
            values::string(&text)
        }
    }

    fn write(&self, ty: &Ty, parts: &mut Vec<Part>) {
        let text = |text: &str| Part::Text(text.to_owned());
        match ty {
            Ty::Integer(_)
            | Ty::Float(_)
            | Ty::Char
            | Ty::Bool
            | Ty::String
            | Ty::Unit
            | Ty::Never => {
                parts.push(Part::Text(ty.to_string()));
            }
            Ty::Parameter(name) => parts.push(Part::Code(parameter(name))),
            Ty::Named { id, arguments, .. } | Ty::Effect { id, arguments, .. } => {
                parts.push(text(self.types.get(id).map_or("", String::as_str)));
                if !arguments.is_empty() {
                    self.write_all("[", arguments, "]", parts);
                }
            }
            Ty::Associated(ty) => parts.push(Part::Code(self.associated(ty))),
            Ty::Array(element) => {
                self.write_all("Array[", slice::from_ref(element), "]", parts);
            }
            Ty::Tuple(types) => self.write_all("(", types, ")", parts),
            Ty::Function {
                parameters,
                result,
                effects,
            } => {
                self.write_all("fn(", parameters, ") -> ", parts);
                self.write(result, parts);
                parts.push(text(" / "));
                self.write(effects, parts);
            }
            // The order of effects does not matter, so they are sorted when the program runs.
            Ty::Row(effects) => {
                parts.push(Part::Code(format!("$.row([{}])", self.effects(effects))));
            }
        }
    }

    /// The evidence for the type parameter knows the type (TYP-34).
    fn associated(&self, ty: &Associated) -> String {
        let mut code = parameter(&ty.of);
        for (position, of) in ty.path.iter().enumerate() {
            if position > 0 {
                code.push('.');
            }
            code.push_str(&part(&self.traits, *of));
        }
        format!("{code}.{}", chosen(&ty.name))
    }

    fn write_all(&self, start: &str, types: &[Ty], end: &str, parts: &mut Vec<Part>) {
        parts.push(Part::Text(start.to_owned()));
        for (position, ty) in types.iter().enumerate() {
            if position > 0 {
                parts.push(Part::Text(", ".to_owned()));
            }
            self.write(ty, parts);
        }
        parts.push(Part::Text(end.to_owned()));
    }
}

/// The name under which an implementation has that of a trait which its trait requires. No function
/// has this name, because names in Asterion contain no `$`.
pub(crate) fn part(traits: &UnorderedMap<ItemId, String>, of: ItemId) -> String {
    format!("${}", traits.get(&of).map_or("", String::as_str))
}

/// The name under which an implementation has the text of a type that it chooses.
pub(crate) fn chosen(name: &str) -> String {
    format!("$type${name}")
}

/// Whether any function or test calls an async runtime built-in.
fn uses_async_built_in(program: &Program) -> bool {
    let functions = program.functions.iter().map(|function| &function.body);
    let tests = program.tests.iter().map(|test| &test.body);
    for body in functions.chain(tests) {
        let mut expressions = body.expressions.iter();
        let found = expressions.any(|(_, expr)| {
            matches!(
                expr,
                Expr::BuiltIn {
                    function: BuiltIn::Async(_),
                    ..
                }
            )
        });
        if found {
            return true;
        }
    }
    false
}

/// The variable with the text of a type parameter. Names in Asterion contain no `$`, and only one that
/// stands for `Self.Item` has a dot (TYP-104).
pub(crate) fn parameter(name: &str) -> String {
    format!("${}", name.replace('.', "$"))
}
