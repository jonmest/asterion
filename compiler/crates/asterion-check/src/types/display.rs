//! Types as text for messages.

use asterion_resolve::{Generic, Primitive};
use asterion_span::{ItemId, Symbol};

use crate::context::Context;
use crate::types::ty::{Function, Ty, TyId, Types};
use crate::types::unify::{Unifier, VariableKind};

/// How deep a type is written out before the rest becomes `...`.
const DEPTH: usize = 6;

/// The effect of a closure that shares a variable which changes (EFF-59).
const MUTATE: &str = "Mutate";

/// Whether the names of types include their modules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Short,
    WithModules,
}

/// Where types come from while code is checked, and afterwards.
pub(crate) trait Lookup {
    fn look_up(&self, ty: TyId) -> &Ty;

    /// What to write for a type that is not known.
    fn default_name(&self, ty: TyId) -> &'static str;
}

impl Lookup for Unifier {
    fn look_up(&self, ty: TyId) -> &Ty {
        self.get(ty)
    }

    fn default_name(&self, ty: TyId) -> &'static str {
        // What the type of a number will be unless something else is needed (LEX-13).
        match self.kind(ty) {
            Some(VariableKind::Integer) => Primitive::I32.name(),
            Some(VariableKind::Float) => Primitive::F64.name(),
            Some(VariableKind::Row) => "{}",
            Some(VariableKind::Any) | None => "_",
        }
    }
}

impl Lookup for Types {
    fn look_up(&self, ty: TyId) -> &Ty {
        self.get(ty)
    }

    fn default_name(&self, _: TyId) -> &'static str {
        "_"
    }
}

/// A type as messages write it, in the code of a declaration with the type parameters `generics`.
/// A type that the checker could not find out is `_`.
#[must_use]
pub fn type_text(context: Context<'_>, generics: &[Generic], types: &Types, ty: TyId) -> String {
    let writer = Writer {
        context,
        generics,
        types,
    };
    writer.text(ty)
}

/// Writes types as text.
pub(crate) struct Writer<'program, 'types, T> {
    pub(crate) context: Context<'program>,
    /// The type parameters of the declaration that is checked.
    pub(crate) generics: &'types [Generic],
    pub(crate) types: &'types T,
}

impl<T: Lookup> Writer<'_, '_, T> {
    pub(crate) fn text(&self, ty: TyId) -> String {
        self.write(ty, Style::Short, 0)
    }

    /// Two different types. If they look the same, their modules are added.
    pub(crate) fn both(&self, one: TyId, other: TyId) -> (String, String) {
        let texts = (self.text(one), self.text(other));
        if texts.0 != texts.1 {
            return texts;
        }
        let long = |ty| self.write(ty, Style::WithModules, 0);
        (long(one), long(other))
    }

    fn write(&self, ty: TyId, style: Style, depth: usize) -> String {
        if depth > DEPTH {
            return "...".to_owned();
        }
        let list = |types: &[TyId]| {
            let types = types
                .iter()
                .map(|ty| match self.write(*ty, style, depth + 1) {
                    // Effects that are not known are as unknown as a type.
                    effects if effects == "{}" => "_".to_owned(),
                    text => text,
                });
            types.collect::<Vec<_>>().join(", ")
        };
        match self.types.look_up(ty) {
            Ty::Error(_) | Ty::Variable(_) => self.types.default_name(ty).to_owned(),
            Ty::Primitive(primitive) => primitive.name().to_owned(),
            Ty::Array(element) => format!("Array[{}]", list(&[*element])),
            Ty::Named(item, arguments) | Ty::Effect(item, arguments) if arguments.is_empty() => {
                self.name(*item, style)
            }
            Ty::Named(item, arguments) | Ty::Effect(item, arguments) => {
                format!("{}[{}]", self.name(*item, style), list(arguments))
            }
            Ty::Param(param) => {
                let generic = self.generics.get(param.position());
                generic.map_or("_".to_owned(), |generic| self.symbol(generic.name))
            }
            Ty::Associated(ty) => {
                let of = self.write(ty.of, style, depth + 1);
                format!("{of}.{}", self.symbol(ty.name))
            }
            Ty::Tuple(parts) => format!("({})", list(parts)),
            Ty::Function(function) => {
                let result = self.write(function.result, style, depth + 1);
                let effects = match self.write(function.row, style, depth + 1) {
                    // `{}` stands for effects that are not known.
                    row if row == "()" || row == "{}" => String::new(),
                    row => format!(" does {row}"),
                };
                let parameters = function.parameters.iter().enumerate();
                let parameters = parameters.map(|(at, parameter)| {
                    let text = self.write(*parameter, style, depth + 1);
                    format!("{}{text}", self.mode(function, at))
                });
                let parameters = parameters.collect::<Vec<_>>().join(", ");
                format!("fn({parameters}) -> {result}{effects}")
            }
            Ty::Row(_) => self.row(ty, style, depth),
            Ty::Shared(_) => MUTATE.to_owned(),
        }
    }

    /// The word before the type of a parameter that says whether the function keeps it: a
    /// function is `local` without the word, and other types with it (MODE-41).
    pub(crate) fn mode(&self, function: &Function, at: usize) -> &'static str {
        let (Some(parameter), Some(is_local)) =
            (function.parameters.get(at), function.local.get(at))
        else {
            return "";
        };
        let is_function = matches!(self.types.look_up(*parameter), Ty::Function(_));
        match (is_function, is_local) {
            (true, false) => "kept ",
            (false, true) => "local ",
            (true, true) | (false, false) => "",
        }
    }

    /// The name of a type, without its type arguments.
    pub(crate) fn name_of(&self, item: ItemId) -> String {
        self.name(item, Style::Short)
    }

    /// The effects of a row, each as text, with the type parameters that stand for others last.
    pub(crate) fn effects(&self, row: TyId) -> Vec<String> {
        self.effect_texts(row, Style::Short, 0)
    }

    /// `E`, `Fail[X]`, `(Fail[X], E)`, or `()`, as in a type (GRM-22)
    fn row(&self, row: TyId, style: Style, depth: usize) -> String {
        let effects = self.effect_texts(row, style, depth);
        match &effects[..] {
            [only] => only.clone(),
            _ => format!("({})", effects.join(", ")),
        }
    }

    fn effect_texts(&self, row: TyId, style: Style, depth: usize) -> Vec<String> {
        let mut effects = Vec::new();
        let mut parameters = Vec::new();
        let mut next = Some(row);
        while let Some(ty) = next
            && let Ty::Row(row) = self.types.look_up(ty)
        {
            for effect in &row.effects {
                let text = self.write(*effect, style, depth + 1);
                if let Ty::Param(_) = self.types.look_up(*effect) {
                    parameters.push(text);
                } else {
                    effects.push(text);
                }
            }
            next = row.rest;
        }
        effects.append(&mut parameters);
        effects
    }

    fn symbol(&self, symbol: Symbol) -> String {
        self.context.text(symbol)
    }

    fn name(&self, item: ItemId, style: Style) -> String {
        let name = self.symbol(item.name);
        match style {
            Style::Short => name,
            Style::WithModules => match self.module(item) {
                Some(module) => format!("{module}.{name}"),
                None => name,
            },
        }
    }

    fn module(&self, item: ItemId) -> Option<String> {
        self.context.program().modules.path_to(item)
    }
}
