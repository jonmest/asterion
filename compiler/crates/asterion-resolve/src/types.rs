//! Types and effect rows as they are written, with their names resolved.

use asterion_diag::ErrorReported;
use asterion_span::{ArenaIndex, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use crate::code::tree::Located;
use crate::lowering::Lowering;
use crate::modules::item_tree::{Item, Visibility};
use crate::modules::module_scope;
use crate::modules::names::{Definition, Primitive};

/// A type in a [`Body`](crate::Body) or [`Signature`](crate::Signature).
pub type TypeId = ArenaIndex<Located<TypeRef>>;

/// A type parameter: its position in the list of the declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ParamId(u32);

impl ParamId {
    /// The type parameter at a position, counted from zero.
    #[must_use]
    pub fn new(position: usize) -> Self {
        Self(u32::try_from(position).unwrap_or(u32::MAX))
    }

    /// Its position, counted from zero.
    #[must_use]
    pub fn position(self) -> usize {
        usize::try_from(self.0).unwrap_or(usize::MAX)
    }
}

/// A type as it is written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeRef {
    /// Code with an error that was reported.
    Error(ErrorReported),
    /// A type that is built in.
    Primitive(Primitive),
    /// `Array[i32]`
    Array(TypeId),
    /// `List[i32]`
    Named(ItemId, Box<[TypeId]>),
    /// A type parameter. It can also stand for a row, which depends on where it is used.
    Param(ParamId),
    /// `I.Item`
    Associated(ParamId, Symbol),
    /// `(A, B)`
    Tuple(Box<[TypeId]>),
    /// `fn(A) -> B / E`
    Function(Box<FunctionType>),
    /// `local unique A`
    WithModes(Box<[Mode]>, TypeId),
    /// `{Http | E}` as a type argument.
    Row(Row),
}

/// `fn(A) -> B / E`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionType {
    /// The types of the parameters.
    pub parameters: Vec<TypeId>,
    /// The type of the result.
    pub result: TypeId,
    /// The effects.
    pub effects: Row,
}

/// A word before a type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// `local`
    Local,
    /// `kept`
    Kept,
    /// `unique`
    Unique,
    /// `once`
    Once,
}

/// `{Http, Fail[X] | E}`
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    /// The effects.
    pub effects: Box<[EffectRef]>,
    /// The type parameter that stands for further effects.
    pub variable: Option<ParamId>,
    /// Something in the row does not exist, so the row may have more effects.
    pub error: Option<ErrorReported>,
}

/// `Fail[X]`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectRef {
    /// The effect.
    pub effect: ItemId,
    /// Its type arguments.
    pub arguments: Box<[TypeId]>,
    /// Its place.
    pub node: NodeId,
}

/// What a name in a type stands for.
enum Found {
    Definition(Definition),
    Param(ParamId),
    Associated(ParamId, SyntaxToken),
    /// `Self` in an implementation.
    Own(TypeId),
}

/// The words of a name, without the dots between them.
pub(crate) fn words(name: &ast::TypeName) -> Vec<SyntaxToken> {
    let tokens = asterion_syntax::child_tokens(name.syntax());
    tokens
        .filter(|token| token.kind() != SyntaxKind::Dot && !token.kind().is_trivia())
        .collect()
}

impl Lowering<'_> {
    pub(crate) fn optional_type(&mut self, ty: Option<&ast::Type>, parent: NodeId) -> TypeId {
        if let Some(ty) = ty {
            return self.ty(ty);
        }
        let error = self.missing(parent);
        self.add_type(TypeRef::Error(error), parent)
    }

    pub(crate) fn add_type(&mut self, content: TypeRef, node: NodeId) -> TypeId {
        self.types.alloc(Located { content, node })
    }

    pub(crate) fn ty(&mut self, ty: &ast::Type) -> TypeId {
        let node = self.node(ty.syntax().clone());
        let content = match ty {
            ast::Type::PathType(path) => self.path_type(path, node),
            ast::Type::TupleType(tuple) => {
                let elements: Vec<_> = tuple.elements().map(|element| self.ty(&element)).collect();
                match elements[..] {
                    [] => TypeRef::Primitive(Primitive::Unit),
                    [only] => return only,
                    _ => TypeRef::Tuple(elements.into()),
                }
            }
            ast::Type::ModeType(with_modes) => {
                let modes = modes(with_modes.syntax());
                let inner = self.optional_type(with_modes.inner().as_ref(), node);
                TypeRef::WithModes(modes, inner)
            }
            ast::Type::FnType(function) => self.function_type(function, node),
        };
        self.add_type(content, node)
    }

    fn function_type(&mut self, function: &ast::FnType, node: NodeId) -> TypeRef {
        let parameters = function
            .params()
            .into_iter()
            .flat_map(|list| list.elements());
        TypeRef::Function(Box::new(FunctionType {
            parameters: parameters.map(|parameter| self.ty(&parameter)).collect(),
            result: self.optional_type(function.return_type().as_ref(), node),
            effects: self.optional_row(function.effects().as_ref()),
        }))
    }

    fn path_type(&mut self, path: &ast::PathType, node: NodeId) -> TypeRef {
        let arguments = self.type_arguments(path.arguments().as_ref());
        let found = match path.name() {
            Some(name) => self.type_name(&name, "type"),
            None => Err(self.missing(node)),
        };
        let content = match found {
            Err(error) | Ok(Found::Definition(Definition::Error(error))) => {
                return TypeRef::Error(error);
            }
            Ok(Found::Definition(Definition::Type(item))) => {
                return TypeRef::Named(item, arguments);
            }
            Ok(Found::Definition(Definition::Primitive(primitive))) => {
                TypeRef::Primitive(primitive)
            }
            Ok(Found::Definition(Definition::Array)) => return self.array_type(&arguments, node),
            Ok(Found::Param(param)) => TypeRef::Param(param),
            Ok(Found::Associated(of, name)) => TypeRef::Associated(of, self.symbol(&name)),
            Ok(Found::Own(ty)) => self.types[ty].content.clone(),
            Ok(Found::Definition(other)) => {
                let (what, rule) = if matches!(other, Definition::Trait(_)) {
                    let what = "a trait; use it as a bound, as in `[T: Show]`";
                    (what, SpecRule::TYP_33)
                } else {
                    ("an effect; effects go after `/`", SpecRule::GRM_08)
                };
                return TypeRef::Error(self.error(rule, node, format!("this is {what}")));
            }
        };
        if !arguments.is_empty() {
            let message = "this type has no type parameters";
            return TypeRef::Error(self.error(SpecRule::TYP_14, node, message));
        }
        content
    }

    // [TYP-30]
    fn array_type(&mut self, arguments: &[TypeId], node: NodeId) -> TypeRef {
        if let [element] = arguments {
            return TypeRef::Array(*element);
        }
        let message = "`Array` needs the type of its elements, as in `Array[i32]`";
        TypeRef::Error(self.error(SpecRule::TYP_14, node, message))
    }

    pub(crate) fn type_arguments(&mut self, arguments: Option<&ast::TypeArgs>) -> Box<[TypeId]> {
        let nodes = arguments
            .into_iter()
            .flat_map(|list| list.syntax().children());
        let mut lowered = Vec::new();
        for node in nodes {
            if let Some(ty) = ast::Type::cast(node.clone()) {
                lowered.push(self.ty(&ty));
            } else if let Some(row) = ast::Row::cast(node.clone()) {
                let content = TypeRef::Row(self.row(&row));
                let node = self.node(node);
                lowered.push(self.add_type(content, node));
            }
        }
        lowered.into()
    }

    /// Resolves the name of a type, trait, or effect.
    fn type_name(&mut self, name: &ast::TypeName, what: &str) -> Result<Found, ErrorReported> {
        let words = words(name);
        let is_lower = |token: &SyntaxToken| token.kind() == SyntaxKind::LowerIdent;
        match &words[..] {
            [only] => self.simple_type_name(only, what),
            [of, item] if of.kind() == SyntaxKind::SelfTypeKw => {
                match self.simple_type_name(of, what)? {
                    Found::Param(param) => Ok(Found::Associated(param, item.clone())),
                    Found::Own(_) | Found::Definition(_) | Found::Associated(..) => {
                        self.chosen_type(item)
                    }
                }
            }
            [module, name] if is_lower(module) => {
                let item = self.item_of(module, name)?;
                self.check_audience(item, name);
                Ok(Found::Definition(module_scope::definition(item)))
            }
            [of, item] => {
                if let Some(param) = self.type_param(self.symbol(of)) {
                    return Ok(Found::Associated(param, item.clone()));
                }
                let message = "a variant is not a type; write the type it belongs to";
                let node = self.node(item.clone());
                Err(self.error(SpecRule::TYP_10, node, message))
            }
            _ => {
                let node = self.node(name.syntax().clone());
                if words.is_empty() {
                    return Err(self.missing(node));
                }
                let message = "modules have no modules inside; import the one you need";
                Err(self.error(SpecRule::MOD_08, node, message))
            }
        }
    }

    /// `Self.Item` in an implementation.
    // [TYP-34]
    fn chosen_type(&mut self, token: &SyntaxToken) -> Result<Found, ErrorReported> {
        let name = self.symbol(token);
        if let Some(own) = self.own_types.iter().find(|own| own.name == name) {
            return Ok(Found::Own(own.ty));
        }
        let text = token.text();
        let message =
            format!("`Self.{text}` is not known yet; write `type {text} = ...` above this");
        Err(self.error(SpecRule::TYP_34, self.node(token.clone()), message))
    }

    fn simple_type_name(
        &mut self,
        token: &SyntaxToken,
        what: &str,
    ) -> Result<Found, ErrorReported> {
        let name = self.symbol(token);
        if let Some(param) = self.type_param(name) {
            return Ok(Found::Param(param));
        }
        if token.kind() == SyntaxKind::SelfTypeKw {
            return self.self_type.map(Found::Own).ok_or_else(|| {
                let message = "`Self` has a meaning only in traits and implementations";
                self.error(SpecRule::TYP_19, self.node(token.clone()), message)
            });
        }
        match self.names.find(name) {
            // Functions, constants, and modules are not types, even if they are called `i32`.
            Some(Definition::Module(_) | Definition::Function(_) | Definition::Const(_)) => {
                match Primitive::named(token.text()) {
                    Some(primitive) => Ok(Found::Definition(Definition::Primitive(primitive))),
                    // The parser has already reported other lowercase names (LEX-08).
                    None => Err(self.missing(self.node(token.clone()))),
                }
            }
            None if token.kind() == SyntaxKind::LowerIdent => {
                Err(self.missing(self.node(token.clone())))
            }
            None => Err(self.unknown(token, what, &[])),
            Some(found) => {
                let item = if let Definition::Type(id)
                | Definition::Trait(id)
                | Definition::Effect(id) = found
                {
                    self.names.program.item(id)
                } else {
                    None
                };
                if let Some(item) = item {
                    self.check_audience(item, token);
                }
                Ok(Found::Definition(found))
            }
        }
    }

    // [MOD-12]
    fn check_audience(&mut self, item: &Item, token: &SyntaxToken) {
        if item.visibility >= self.audience {
            return;
        }
        let who = match self.audience {
            Visibility::Public => "everyone",
            Visibility::Package | Visibility::Private => "the whole package",
        };
        let message = format!(
            "this declaration is for {who}, but `{}` is not",
            token.text()
        );
        let node = self.node(token.clone());
        self.error(SpecRule::MOD_12, node, message);
    }

    pub(crate) fn optional_row(&mut self, row: Option<&ast::Row>) -> Row {
        row.map_or_else(Row::default, |row| self.row(row))
    }

    pub(crate) fn row(&mut self, row: &ast::Row) -> Row {
        let mut error = None;
        let mut effects = Vec::new();
        for effect in row.effects() {
            match self.effect(&effect) {
                Ok(effect) => effects.push(effect),
                Err(reported) => error = Some(reported),
            }
        }
        let variable = row.variable().and_then(|token| {
            let param = self.type_param(self.symbol(&token));
            if param.is_none() {
                error = Some(self.unknown_row_variable(&token));
            }
            param
        });
        Row {
            effects: effects.into(),
            variable,
            error,
        }
    }

    fn unknown_row_variable(&mut self, token: &SyntaxToken) -> ErrorReported {
        let text = token.text();
        let is_effect = matches!(
            self.names.find(self.symbol(token)),
            Some(Definition::Effect(_))
        );
        let message = if is_effect {
            format!("effects go in braces, as in `/ {{{text}}}`")
        } else {
            format!("there is no type parameter called `{text}` here")
        };
        let node = self.node(token.clone());
        self.error(SpecRule::GRM_08, node, message)
    }

    pub(crate) fn effect(&mut self, effect: &ast::EffectRef) -> Result<EffectRef, ErrorReported> {
        let node = self.node(effect.syntax().clone());
        let arguments = self.type_arguments(effect.arguments().as_ref());
        let Some(name) = effect.name() else {
            return Err(self.missing(node));
        };
        match self.type_name(&name, "effect")? {
            Found::Definition(Definition::Effect(effect)) => Ok(EffectRef {
                effect,
                arguments,
                node,
            }),
            Found::Definition(Definition::Error(error)) => Err(error),
            Found::Param(_) => {
                let message = "a type parameter for effects goes last, as in `{Http | E}`";
                Err(self.error(SpecRule::GRM_08, node, message))
            }
            Found::Definition(_) | Found::Associated(..) | Found::Own(_) => {
                let message = "this is not an effect";
                Err(self.error(SpecRule::MOD_24, node, message))
            }
        }
    }

    /// Resolves the name of a trait.
    pub(crate) fn trait_name(&mut self, name: &ast::TypeName) -> Result<ItemId, ErrorReported> {
        let node = self.node(name.syntax().clone());
        match self.type_name(name, "trait")? {
            Found::Definition(Definition::Trait(item)) => Ok(item),
            Found::Definition(Definition::Error(error)) => Err(error),
            Found::Definition(_) | Found::Param(_) | Found::Associated(..) | Found::Own(_) => {
                Err(self.error(SpecRule::TYP_20, node, "this is not a trait"))
            }
        }
    }

    /// Resolves the part of `Order.new` or `OrderStatus.Open` before the dot. The first is never
    /// `Self` in an implementation.
    pub(crate) fn owner(&mut self, words: &[SyntaxToken]) -> Result<Owner, ErrorReported> {
        let found = match words {
            [module, name] => {
                Found::Definition(module_scope::definition(self.item_of(module, name)?))
            }
            [name] => self.simple_type_name(name, "type")?,
            _ => return Err(self.missing(NodeId::ROOT)),
        };
        match found {
            Found::Definition(definition) => Ok(Owner::Definition(definition)),
            Found::Param(param) | Found::Associated(param, _) => Ok(Owner::Param(param)),
            Found::Own(ty) => match &self.types[ty].content {
                TypeRef::Named(item, _) => Ok(Owner::Definition(Definition::Type(*item))),
                TypeRef::Primitive(primitive) => {
                    Ok(Owner::Definition(Definition::Primitive(*primitive)))
                }
                TypeRef::Array(_) => Ok(Owner::Definition(Definition::Array)),
                TypeRef::Param(param) => Ok(Owner::Param(*param)),
                TypeRef::Error(error) => Err(*error),
                TypeRef::Associated(..)
                | TypeRef::Tuple(_)
                | TypeRef::Function(_)
                | TypeRef::WithModes(..)
                | TypeRef::Row(_) => {
                    let message = "this type has no variants";
                    let node = words
                        .last()
                        .map_or(NodeId::ROOT, |word| self.node(word.clone()));
                    Err(self.error(SpecRule::TYP_40, node, message))
                }
            },
        }
    }
}

/// What comes before the dot in `Order.new`.
pub(crate) enum Owner {
    Definition(Definition),
    Param(ParamId),
}

/// The words before a type or before `self`.
pub(crate) fn modes(syntax: &SyntaxNode) -> Box<[Mode]> {
    let tokens = syntax.children_with_tokens();
    tokens.filter_map(|token| mode(token.kind())).collect()
}

fn mode(kind: SyntaxKind) -> Option<Mode> {
    const MODES: [(SyntaxKind, Mode); 4] = [
        (SyntaxKind::LocalKw, Mode::Local),
        (SyntaxKind::KeptKw, Mode::Kept),
        (SyntaxKind::UniqueKw, Mode::Unique),
        (SyntaxKind::OnceKw, Mode::Once),
    ];
    MODES
        .iter()
        .find(|(other, _)| *other == kind)
        .map(|(_, mode)| *mode)
}
