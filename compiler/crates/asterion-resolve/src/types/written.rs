//! Types and effect rows as they are written, with their names resolved.

use asterion_diag::{ErrorReported, Report};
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
    /// `Self` or `Self.Item` in an implementation: the same as the other type, which is written
    /// in the implementation. Problems in it are reported there.
    Own(TypeId),
    /// `Self.Item` in an implementation that does not choose `Item`. The implementation of a
    /// required trait for the first type chooses it. The item is the implementation.
    Chosen(TypeId, ItemId, Symbol),
    /// `(A, B)`
    Tuple(Box<[TypeId]>),
    /// `fn(A) -> B does E`
    Function(Box<FunctionType>),
    /// `local unique A`
    WithModes(Box<[Mode]>, TypeId),
    /// `Http` or `(Http, E)` as a type argument.
    Row(Row),
}

/// `fn(A) -> B does E`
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

/// `Http, Fail[X], E`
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
pub(super) enum Found {
    Definition(Definition),
    Param(ParamId),
    Associated(ParamId, SyntaxToken),
    /// `Self` in an implementation.
    Own(TypeId),
    /// `Self.Item` in an implementation, which gets `Item` from a trait that its trait requires.
    Chosen(TypeId, SyntaxToken),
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
        let found = match path.name() {
            Some(name) => self.type_name(&name, "type"),
            None => Err(self.missing(node)),
        };
        // Only the type says whether an argument stands for a type or for effects.
        let failed = match &found {
            Err(error) | Ok(Found::Definition(Definition::Error(error))) => Some(*error),
            Ok(_) => None,
        };
        if let Some(error) = failed {
            return TypeRef::Error(error);
        }
        let arguments = self.type_arguments(path.arguments().as_ref());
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
            Ok(Found::Own(ty)) => TypeRef::Own(ty),
            Ok(Found::Chosen(of, name)) => TypeRef::Chosen(
                of,
                self.implementation.unwrap_or(self.item),
                self.symbol(&name),
            ),
            Ok(Found::Definition(other)) => {
                let (what, rule) = if matches!(other, Definition::Trait(_)) {
                    let what = "a trait and not a type; write a type parameter that has the trait, \
                                as in `fn show[T: Display](value: T)`";
                    (what, SpecRule::TYP_33)
                } else {
                    (
                        "an effect and not a type; write effects after `does`, as in `fn f() -> \
                         i32 does Console`",
                        SpecRule::EFF_04,
                    )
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
            let Some(ty) = ast::Type::cast(node.clone()) else {
                continue;
            };
            match self.row_argument(&ty) {
                Some(row) => {
                    let node = self.node(node);
                    lowered.push(self.add_type(TypeRef::Row(row), node));
                }
                None => lowered.push(self.ty(&ty)),
            }
        }
        lowered.into()
    }

    /// Resolves the name of a type, trait, or effect.
    pub(super) fn type_name(
        &mut self,
        name: &ast::TypeName,
        what: &str,
    ) -> Result<Found, ErrorReported> {
        let words = words(name);
        let is_lower = |token: &SyntaxToken| token.kind() == SyntaxKind::LowerIdent;
        match &words[..] {
            [only] => self.simple_type_name(only, what),
            [of, item] if of.kind() == SyntaxKind::SelfTypeKw => {
                match self.simple_type_name(of, what)? {
                    Found::Param(param) => Ok(Found::Associated(param, item.clone())),
                    Found::Own(of) => self.chosen_type(Some(of), item),
                    Found::Definition(_) | Found::Associated(..) | Found::Chosen(..) => {
                        self.chosen_type(None, item)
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
                Err(self.not_a_type(item))
            }
            [.., module, of, item] if is_lower(module) && !is_lower(of) => {
                Err(self.not_a_type(item))
            }
            _ => {
                let node = self.node(name.syntax().clone());
                if words.is_empty() {
                    return Err(self.missing(node));
                }
                let message = "a type has at most one module before it; import the module that \
                               declares it";
                Err(self.error(SpecRule::MOD_08, node, message))
            }
        }
    }

    /// Reports `Status.Open` or `order.Status.Open` where a type is expected.
    fn not_a_type(&mut self, variant: &SyntaxToken) -> ErrorReported {
        let message = "a variant is not a type; write the type that has this variant";
        let node = self.node(variant.clone());
        self.error(SpecRule::TYP_10, node, message)
    }

    /// `Self.Item` in an implementation.
    // [TYP-34]
    fn chosen_type(
        &mut self,
        of: Option<TypeId>,
        token: &SyntaxToken,
    ) -> Result<Found, ErrorReported> {
        let name = self.symbol(token);
        if let Some(own) = self.own_types.iter().find(|own| own.name == name) {
            return Ok(Found::Own(own.ty));
        }
        // A trait that the trait of the implementation requires can have it. A type that this
        // implementation chooses further down is not known yet, so that no type contains itself.
        if let (Some(of), Some(_)) = (of, self.implementation)
            && !self.own_names.contains(&name)
        {
            return Ok(Found::Chosen(of, token.clone()));
        }
        let text = token.text();
        let message = format!(
            "`Self.{text}` is not known here; write the type itself, or `type {text} = ...` above \
             this"
        );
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
                let message = "`Self` can be used only in a `trait` or an `impl`; write the name \
                               of the type";
                self.error(SpecRule::TYP_19, self.node(token.clone()), message)
            });
        }
        match self.find(token) {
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
    pub(crate) fn check_audience(&mut self, item: &Item, token: &SyntaxToken) {
        // The effect reports its own types.
        let modules = self.names.program.modules;
        if item.audience(modules) >= self.audience || self.is_copied(token) {
            return;
        }
        let (who, word) = match self.audience {
            Visibility::Public => ("everyone", "pub"),
            Visibility::Package | Visibility::Private => ("the whole package", "pub(pkg)"),
        };
        let message = format!(
            "{who} can use this declaration, but not the `{}` in it",
            token.text()
        );
        let node = self.node(token.clone());
        let report = Report::new(SpecRule::MOD_12, self.place(node), message);
        let of = self.item;
        let declared = self.names.program.item(of);
        // An index makes it visible to more than its own module does (MOD-33).
        let by_index = declared.filter(|declared| declared.visibility < self.audience);
        let index = by_index.and_then(|_| modules.path_to(of));
        self.diagnostics.error(match index {
            Some(index) => report.note(format!(
                "`{index}` exports `{}` with `pub import`: add `{}` there as well",
                self.text(of.name),
                token.text()
            )),
            None => report.note(format!(
                "write `{word}` before `{0}` where it is declared, or leave `{0}` out here",
                token.text()
            )),
        });
    }

    /// Resolves the name of a trait.
    pub(crate) fn trait_name(&mut self, name: &ast::TypeName) -> Result<ItemId, ErrorReported> {
        match self.type_name(name, "trait")? {
            Found::Definition(Definition::Trait(item)) => Ok(item),
            Found::Definition(Definition::Error(error)) => Err(error),
            Found::Definition(_)
            | Found::Param(_)
            | Found::Associated(..)
            | Found::Own(_)
            | Found::Chosen(..) => Err(self.no_trait(name)),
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
            // `simple_type_name` never finds `Self.Item`.
            Found::Chosen(..) => Err(self.missing(NodeId::ROOT)),
            Found::Own(ty) => match &self.types[ty].content {
                TypeRef::Named(item, _) => Ok(Owner::Definition(Definition::Type(*item))),
                TypeRef::Primitive(primitive) => {
                    Ok(Owner::Definition(Definition::Primitive(*primitive)))
                }
                TypeRef::Array(_) => Ok(Owner::Definition(Definition::Array)),
                TypeRef::Param(param) => Ok(Owner::Param(*param)),
                TypeRef::Error(error) => Err(*error),
                TypeRef::Associated(..)
                | TypeRef::Chosen(..)
                | TypeRef::Own(_)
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
