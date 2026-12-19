//! Turns types as they are written into complete types.

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_resolve::{
    EffectRef, FunctionSignature, Generic, Located, Mode, Row, Signature, TypeDefinition, TypeId,
    TypeRef,
};
use asterion_span::{Arena, ItemId, NodeId, Symbol, UnorderedMap};
use asterion_spec::SpecRule;

use crate::code::calls;
use crate::context::{Context, Declared};
use crate::traits::named;
use crate::types::limits::{ALIAS_DEPTH, ALIASES, TYPE_DEPTH, TYPE_SIZE};
use crate::types::modes::Parameters;
use crate::types::parameters;
use crate::types::ty::{self, Ty, TyId, Types};

/// Turns types as they are written into complete types.
///
/// Problems are reported only for the declaration that is checked. The types of other declarations
/// can contain errors as well, but those are reported when it is their turn.
pub(crate) struct Written<'program, 'state> {
    pub(super) context: Context<'program>,
    pub(super) types: &'state mut Types,
    diagnostics: &'state mut Diagnostics,
    /// The declaration that is checked.
    pub(super) item: ItemId,
    /// The aliases that are being replaced, from the outside to the inside.
    aliases: Vec<ItemId>,
    /// How many aliases were replaced.
    count: usize,
    /// The associated types that are being replaced by what a bound says.
    pub(super) fixed: Vec<Replaced>,
    /// The node that is responsible for problems, while an alias is replaced.
    pub(super) origin: Option<NodeId>,
    /// For the types seen so far, which of their type parameters stand for effects.
    pub(super) rows: UnorderedMap<ItemId, Box<[bool]>>,
    /// The types and effects with bounds that the declaration names itself (TYP-20).
    pub(crate) with_bounds: Vec<WithBounds>,
}

/// A type or effect whose type parameters have bounds, where it is named or a value of it is
/// created. The type arguments have to fit the bounds (TYP-20).
#[derive(Debug, Clone)]
pub(crate) struct WithBounds {
    /// The type, alias, or effect.
    pub(crate) item: ItemId,
    pub(crate) arguments: Box<[TyId]>,
    pub(crate) node: NodeId,
}

/// An associated type of a type that is being replaced by what a bound says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Replaced {
    pub(super) of: TyId,
    pub(super) name: Symbol,
}

/// A list of written types, and what its type parameters stand for.
#[derive(Clone, Copy)]
pub(crate) struct Source<'source> {
    pub(crate) written: &'source Arena<Located<TypeRef>>,
    /// The type parameters.
    pub(crate) generics: &'source [Generic],
    /// The types that the bounds of the type parameters mention.
    pub(crate) in_bounds: &'source Arena<Located<TypeRef>>,
    pub(crate) arguments: &'source [TyId],
}

impl<'source> Source<'source> {
    /// The types in a signature.
    pub(crate) fn new(signature: &'source Signature, arguments: &'source [TyId]) -> Self {
        Self {
            written: &signature.types,
            generics: &signature.generics,
            in_bounds: &signature.types,
            arguments,
        }
    }

    /// The same, for a type that a bound mentions.
    pub(super) fn of_bounds(self) -> Self {
        Self {
            written: self.in_bounds,
            ..self
        }
    }
}

impl<'program, 'state> Written<'program, 'state> {
    pub(crate) fn new(
        context: Context<'program>,
        item: ItemId,
        types: &'state mut Types,
        diagnostics: &'state mut Diagnostics,
    ) -> Self {
        Self {
            context,
            types,
            diagnostics,
            item,
            aliases: Vec::new(),
            count: 0,
            fixed: Vec::new(),
            origin: None,
            rows: UnorderedMap::default(),
            with_bounds: Vec::new(),
        }
    }

    /// Remembers that the declaration names a type or effect, if it has bounds. What other
    /// declarations name, as an alias does, is checked there.
    fn remember(&mut self, item: ItemId, arguments: &[TyId], node: NodeId) {
        if self.origin.is_some() || !named::has_bounds(item, &self.context) {
            return;
        }
        self.with_bounds.push(WithBounds {
            item,
            arguments: arguments.into(),
            node,
        });
    }

    /// Converts types whose problems are reported elsewhere, discarding any diagnostics.
    pub(crate) fn silent<T>(
        context: Context<'program>,
        item: ItemId,
        types: &mut Types,
        run: impl FnOnce(&mut Written<'program, '_>) -> T,
    ) -> T {
        let mut hidden = Diagnostics::default();
        let mut written = Written::new(context, item, types, &mut hidden);
        run(&mut written)
    }

    /// The type that an alias stands for, which has to be different from itself.
    pub(crate) fn alias(&mut self, target: TypeId, source: Source<'_>) -> TyId {
        self.aliases.push(self.item);
        let ty = self.alias_target(target, source);
        self.aliases.pop();
        ty
    }

    /// The type that an alias stands for, where `kept` before a function type says that a parameter
    /// of the alias keeps its argument (MODE-41). Other modes are checked as for any type.
    fn alias_target(&mut self, target: TypeId, source: Source<'_>) -> TyId {
        let Located { content, node } = &source.written[target];
        let TypeRef::WithModes(modes, inner) = content else {
            return self.ty(target, source);
        };
        let is_function = matches!(source.written[*inner].content, TypeRef::Function(_));
        if **modes == [Mode::Kept] && is_function {
            return self.ty(*inner, source);
        } else if !modes.contains(&Mode::Kept) {
            return self.ty(target, source);
        }
        let message = "in an alias, `kept` is written only before a function type";
        let error = self.error(SpecRule::MODE_41, *node, message.to_owned());
        self.types.error(error)
    }

    pub(crate) fn ty(&mut self, id: TypeId, source: Source<'_>) -> TyId {
        let Located { content, node } = &source.written[id];
        let node = *node;
        match content {
            TypeRef::Error(error) => self.types.error(*error),
            TypeRef::Primitive(primitive) => self.types.primitive(*primitive),
            TypeRef::Array(element) => {
                let element = self.ty(*element, source);
                self.add(Ty::Array(element), node)
            }
            TypeRef::Param(param) => match source.arguments.get(param.position()) {
                Some(argument) if matches!(self.types.get(*argument), Ty::Row(_)) => {
                    let message = "this type parameter stands for effects, so it cannot be a type";
                    let error = self.error(SpecRule::EFF_38, node, message.to_owned());
                    self.types.error(error)
                }
                Some(argument) => *argument,
                None => self.broken(node, "a type parameter has no argument"),
            },
            TypeRef::Named(item, arguments) => {
                let arguments = self.named_arguments(*item, arguments, source);
                self.named(*item, arguments, node)
            }
            TypeRef::Tuple(parts) => {
                let parts = self.all(parts, source);
                self.add(Ty::Tuple(parts), node)
            }
            TypeRef::Function(function) => {
                let Parameters {
                    types: parameters,
                    local,
                } = self.parameters(&function.parameters, source);
                let result = self.ty(function.result, source);
                let row = self.row(&function.effects, source, node);
                let function = ty::Function {
                    parameters,
                    local,
                    result,
                    row,
                };
                self.add(Ty::Function(function), node)
            }
            TypeRef::WithModes(modes, _) => self.misplaced_mode(modes, node),
            TypeRef::Associated(param, name) => self.associated(*param, *name, source, node),
            TypeRef::Own(written) => {
                let before = self.origin;
                self.origin = before.or(Some(node));
                let ty = self.ty(*written, source);
                self.origin = before;
                ty
            }
            TypeRef::Chosen(of, implementation, name) => {
                let of = self.ty(*of, source);
                self.chosen(of, *implementation, *name, node)
            }
            TypeRef::Row(_) => self.unexpected_row(node),
        }
    }

    fn all(&mut self, types: &[TypeId], source: Source<'_>) -> Box<[TyId]> {
        types.iter().map(|ty| self.ty(*ty, source)).collect()
    }

    /// The effects after `does`.
    pub(crate) fn row(&mut self, row: &Row, source: Source<'_>, node: NodeId) -> TyId {
        if let Some(error) = row.error {
            return self.types.error(error);
        }
        let mut effects = Vec::new();
        for effect in &row.effects {
            let effect = self.effect(effect, source);
            if let Ty::Error(_) = self.types.get(effect) {
                return effect;
            }
            effects.push(effect);
        }
        let mut rest = None;
        if let Some(parameter) = row.variable {
            let Some(argument) = source.arguments.get(parameter.position()) else {
                return self.broken(node, "a type parameter has no argument");
            };
            match self.types.get(*argument) {
                Ty::Row(more) => {
                    effects.extend(&more.effects);
                    rest = more.rest;
                }
                Ty::Variable(_) => rest = Some(*argument),
                Ty::Error(_) => return *argument,
                Ty::Primitive(_)
                | Ty::Array(_)
                | Ty::Named(..)
                | Ty::Param(_)
                | Ty::Associated(_)
                | Ty::Tuple(_)
                | Ty::Function(_)
                | Ty::Effect(..) => {
                    let message = "this type parameter stands for a type, and not for effects";
                    let error = self.error(SpecRule::EFF_38, node, message.to_owned());
                    return self.types.error(error);
                }
            }
        }
        let row = ty::Row {
            rest,
            ..ty::Row::sorted(effects)
        };
        self.types.add(Ty::Row(row))
    }

    pub(crate) fn effect(&mut self, effect: &EffectRef, source: Source<'_>) -> TyId {
        let EffectRef {
            effect: item, node, ..
        } = *effect;
        let Some(declared) = self.context.effect(item) else {
            return self.effect_name(effect);
        };
        if parameters::has_row_parameters_in(declared.signature, &self.context) {
            let message = effect_with_row(&self.context.text(item.name));
            let error = self.error(SpecRule::EFF_38, node, message);
            return self.types.error(error);
        }
        let arguments = self.all(&effect.arguments, source);
        let expected = declared.signature.generics.len();
        if arguments.len() != expected {
            let message = if self.context.fail() == Some(item) {
                "`Fail` needs the type of the error, as in `Fail[String]`".to_owned()
            } else {
                self.wrong_arguments(item, expected, arguments.len())
            };
            let error = self.error(SpecRule::EFF_02, node, message);
            return self.types.error(error);
        }
        self.remember(item, &arguments, node);
        self.add(Ty::Effect(item, arguments), node)
    }

    /// A name for several effects that is still in a row: all others were replaced by their
    /// effects after the names were resolved (EFF-37).
    fn effect_name(&mut self, effect: &EffectRef) -> TyId {
        let EffectRef {
            effect: item, node, ..
        } = *effect;
        let signature = (self.context.signatures)(item);
        if signature.is_some_and(|signature| !signature.generics.is_empty()) {
            let error = self.error(SpecRule::EFF_37, node, EFFECT_NAMES.to_owned());
            return self.types.error(error);
        }
        let name = self.context.text(item.name);
        let stands_for_itself = signature.is_some_and(|signature| {
            asterion_resolve::stands_for_itself(signature, self.context.signatures)
        });
        let (rule, message) = if stands_for_itself {
            let message = format!("`{name}` stands for itself, so it names no effects");
            (SpecRule::EFF_37, message)
        } else if effect.arguments.is_empty() {
            let message = format!(
                "`{name}` is a name for several effects, and cannot be handled itself: write \
                 the effect"
            );
            (SpecRule::EFF_37, message)
        } else {
            let found = effect.arguments.len();
            (SpecRule::EFF_02, self.wrong_arguments(item, 0, found))
        };
        let error = self.error(rule, node, message);
        self.types.error(error)
    }

    fn wrong_arguments(&self, item: ItemId, expected: usize, found: usize) -> String {
        let name = self.context.text(item.name);
        match (expected, found) {
            (0, _) => format!("`{name}` has no type parameters"),
            (1, 0) if self.row_parameters(item).first() == Some(&true) => {
                format!("`{name}` needs effects as its argument, as in `{name}[()]` for none")
            }
            (1, 0) => format!("`{name}` needs a type argument, as in `{name}[i32]`"),
            (_, _) => {
                let needed = calls::count(expected, "type argument");
                format!("`{name}` needs {needed}, but gets {found}")
            }
        }
    }

    /// The type `item` with its arguments. An alias is replaced by what it stands for (TYP-13).
    pub(crate) fn named(&mut self, item: ItemId, arguments: Box<[TyId]>, node: NodeId) -> TyId {
        let Some(declared) = self.context.declared(item) else {
            return self.broken(node, "a type has no declaration");
        };
        let (expected, found) = (declared.generics.len(), arguments.len());
        if expected != found {
            let message = self.wrong_arguments(item, expected, found);
            let error = self.error(SpecRule::TYP_14, node, message);
            return self.types.error(error);
        }
        self.remember(item, &arguments, node);
        if let TypeDefinition::Alias(_) = declared.definition {
            return self.replace(item, &declared, &arguments, node);
        }
        self.add(Ty::Named(item, arguments), node)
    }

    fn replace(
        &mut self,
        alias: ItemId,
        declared: &Declared<'_>,
        arguments: &[TyId],
        node: NodeId,
    ) -> TyId {
        let TypeDefinition::Alias(target) = declared.definition else {
            return self.broken(node, "this is not an alias");
        };
        self.count += 1;
        let name = || self.context.text(alias.name);
        let problem = if self.aliases.contains(&alias) {
            let message = format!("the alias `{}` stands for itself", name());
            Some((SpecRule::TYP_13, message))
        } else if self.aliases.len() >= ALIAS_DEPTH || self.count > ALIASES {
            let message = format!("`{}` leads to too many other aliases", name());
            Some((SpecRule::ARC_20, message))
        } else {
            None
        };
        if let Some((rule, message)) = problem {
            // The alias that stands for itself is the one to report it.
            let is_own = alias == self.item || rule == SpecRule::ARC_20;
            let error = if is_own {
                let node = self.origin.unwrap_or(node);
                let report = Report::new(rule, self.place(node), message);
                self.diagnostics.error(report)
            } else {
                self.error(rule, node, message)
            };
            return self.types.error(error);
        }
        let before = self.origin;
        self.origin = before.or(Some(node));
        self.aliases.push(alias);
        let ty = self.alias_target(*target, Source::new(declared.signature, arguments));
        self.aliases.pop();
        self.origin = before;
        ty
    }

    pub(super) fn add(&mut self, ty: Ty, node: NodeId) -> TyId {
        let id = self.types.add(ty);
        if self.types.depth(id) <= TYPE_DEPTH && self.types.size(id) <= TYPE_SIZE {
            return id;
        }
        let place = self.place(self.origin.unwrap_or(node));
        let report = Report::new(SpecRule::ARC_20, place, "this type is too large");
        let error = self.diagnostics.error(report);
        self.types.error(error)
    }

    pub(super) fn place(&self, node: NodeId) -> Location {
        Location::node(self.item, node)
    }

    pub(super) fn error(&mut self, rule: SpecRule, node: NodeId, message: String) -> ErrorReported {
        let report = Report::new(rule, self.place(node), message);
        if self.origin.is_some() {
            // The declaration of the alias reports this.
            return Diagnostics::default().error(report);
        }
        self.diagnostics.error(report)
    }

    pub(super) fn unsupported(&mut self, rule: SpecRule, node: NodeId, what: &str) -> TyId {
        let error = self.error(rule, node, not_supported(what));
        self.types.error(error)
    }

    pub(super) fn broken(&mut self, node: NodeId, message: &str) -> TyId {
        let place = self.place(self.origin.unwrap_or(node));
        let error = ice!(self.diagnostics, place, "{message}");
        self.types.error(error)
    }
}

/// The message about using an effect that has a parameter for effects, which only a type can have
/// (EFF-38). Its declaration says what is wrong.
pub(crate) fn effect_with_row(name: &str) -> String {
    format!(
        "`{name}` cannot be used, because an effect cannot have a parameter that stands for effects"
    )
}

/// A name for several effects with type parameters, which no rule gives it (EFF-37).
pub(crate) const EFFECT_NAMES: &str = "a name for several effects has no type parameters";

/// The message about a part of the language that the compiler does not know yet (PAT-17).
pub(crate) fn not_supported(what: &str) -> String {
    format!("{what} not supported yet")
}

/// The types of a function.
pub(crate) struct FunctionTypes {
    pub(crate) parameters: Box<[TyId]>,
    /// Which parameters do not keep their argument (MODE-41).
    pub(crate) local: Box<[bool]>,
    pub(crate) result: TyId,
    pub(crate) row: TyId,
}

impl FunctionTypes {
    /// The same function with other types.
    pub(crate) fn change(self, mut change: impl FnMut(TyId) -> TyId) -> Self {
        Self {
            parameters: self.parameters.iter().map(|ty| change(*ty)).collect(),
            local: self.local,
            result: change(self.result),
            row: change(self.row),
        }
    }
}

/// The types of a function or operation.
pub(crate) fn function_types(
    written: &mut Written<'_, '_>,
    function: &FunctionSignature,
    source: Source<'_>,
) -> FunctionTypes {
    let parameters: Vec<_> = function
        .parameters
        .iter()
        .map(|parameter| parameter.ty)
        .collect();
    let Parameters {
        types: parameters,
        local,
    } = written.parameters(&parameters, source);
    FunctionTypes {
        parameters,
        local,
        result: written.ty(function.result, source),
        row: written.row(&function.effects, source, NodeId::ROOT),
    }
}
