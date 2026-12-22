//! What other code needs to know about a declaration (TYP-16).

use asterion_diag::{Diagnostics, ErrorReported};
use asterion_span::{Arena, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::code::tree::Located;
use crate::defaults::ParameterDefault;
use crate::derive;
use crate::lowering::{self, Lowering};
use crate::modules::item_tree::Visibility;
use crate::modules::names::Names;
use crate::operations::Operation;
use crate::source_map::{Declaration, Member, Parent};
use crate::types::{self, Row, TypeId, TypeRef};

/// A declaration without its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// The type parameters, after those of the trait or implementation around a function.
    pub generics: Vec<Generic>,
    /// The trait or implementation around a function.
    pub enclosing: Option<Enclosing>,
    /// All types in the signature.
    pub types: Arena<Located<TypeRef>>,
    /// The part that depends on what is declared.
    pub kind: SignatureKind,
}

impl Signature {
    /// Whether a type stands anywhere in the signature.
    #[must_use]
    pub fn names(&self, item: ItemId) -> bool {
        let mut types = self.types.iter();
        types.any(|(_, ty)| matches!(ty.content, TypeRef::Named(named, _) if named == item))
    }
}

/// The trait or implementation that a function belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Enclosing {
    /// The trait or implementation.
    pub item: ItemId,
    /// How many of the type parameters belong to it. In a trait, that is only `Self`.
    pub generics: usize,
}

/// The part of a signature that depends on what is declared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignatureKind {
    /// `fn`, also in an `extern` block.
    Function(FunctionSignature),
    /// `type`
    Type(TypeDefinition, Vec<Derived>),
    /// The type of a top-level `let`.
    Const(TypeId),
    /// A test, which has no parameters and no result.
    Test,
    /// `effect`
    Effect(Vec<Operation>),
    /// `trait`
    Trait(Trait),
    /// `impl`
    Impl(Implementation),
    /// `effect App = Db, Log`: a name for several effects (EFF-37).
    EffectName(Row),
    /// An `extern` block, which declares nothing itself.
    Unsupported,
}

/// A trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    /// The traits that a type needs as well (TYP-36).
    pub required: Vec<Bound>,
    /// The types that each implementation chooses (TYP-34).
    pub types: Vec<AssociatedType>,
    /// Its functions. Their first type parameter is `Self`.
    pub members: Vec<Member>,
}

/// An implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Implementation {
    /// The trait.
    pub of: Result<ItemId, ErrorReported>,
    /// The place where the trait is named.
    pub node: NodeId,
    /// The type.
    pub target: TypeId,
    /// The type that `target` wraps, if this comes from `deriving` on an `opaque` type. All functions
    /// are then those of that type (MOD-17).
    pub inside: Option<TypeId>,
    /// The types that it chooses (TYP-34).
    pub types: Vec<Binding>,
    /// Its functions. Their first type parameters are those of the implementation.
    pub members: Vec<Member>,
}

/// A type parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generic {
    /// Its name.
    pub name: Symbol,
    /// Whether it can stand for types with `once` values.
    pub is_once: bool,
    /// The traits that the type has to implement.
    pub bounds: Vec<Bound>,
    /// Its place.
    pub node: NodeId,
}

/// `Iter[Item = i32]` after a type parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    /// The trait.
    pub of: Result<ItemId, ErrorReported>,
    /// The associated types that it fixes.
    pub bindings: Vec<Binding>,
    /// Its place.
    pub node: NodeId,
}

/// `type Item` in a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssociatedType {
    /// Its name.
    pub name: Symbol,
    /// Its place.
    pub node: NodeId,
}

/// `Item = i32` in a bound or an implementation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// The associated type.
    pub name: Symbol,
    /// What it is.
    pub ty: TypeId,
    /// Its place.
    pub node: NodeId,
}

/// The parameters, result, and effects of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionSignature {
    /// The parameters.
    pub parameters: Vec<Parameter>,
    /// The type of the result.
    pub result: TypeId,
    /// The effects.
    pub effects: Row,
}

/// A parameter of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TypeId,
    /// The value that a call which leaves the parameter out gives it (EXP-08).
    pub default: Option<ParameterDefault>,
}

/// What a type consists of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeDefinition {
    /// `{ id: i32 }`
    Record(Vec<Field>),
    /// `| A | B(i32)`
    Sum(Vec<Variant>),
    /// `type A = B`
    Alias(TypeId),
    /// `opaque type A = B`, where `B` is not written out as a record or sum type.
    Wrapper(TypeId),
}

/// A field of a record or variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TypeId,
    /// Its place.
    pub node: NodeId,
}

/// A variant of a sum type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    /// Its name.
    pub name: Symbol,
    /// What it contains.
    pub payload: Payload,
    /// Its place.
    pub node: NodeId,
}

/// What a variant contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Nothing.
    Nothing,
    /// `(A, B)`
    Positional(Vec<TypeId>),
    /// `{ a: A, b: B }`
    Labeled(Vec<Field>),
}

/// `Decode(parse)` after `deriving`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Derived {
    /// The trait.
    pub of: Result<ItemId, ErrorReported>,
    /// The function that checks the value.
    pub function: Option<Symbol>,
    /// Its place.
    pub node: NodeId,
    /// The trait as it is written, such as `Codec` or `Decode(parse)`, for advice.
    pub written: Symbol,
}

/// Resolves the signature of a declaration. `syntax_error` is the proof that the parser reported
/// errors in this file, if it did.
#[must_use]
pub fn signature(
    declaration: &Declaration,
    names: &Names<'_>,
    syntax_error: Option<ErrorReported>,
) -> (Signature, Diagnostics) {
    let mut lowering = Lowering::new(names, declaration, syntax_error);
    if let Parent::Derived(derivation) = &declaration.parent {
        return derive::signature::signature(declaration, derivation, lowering);
    }
    let item = names.program.item(declaration.id);
    lowering.audience = item.map_or(Visibility::Private, |item| item.visibility);
    let generics = lowering.all_generics(declaration);
    let kind = match &declaration.syntax {
        ast::Item::Fn(function) => {
            SignatureKind::Function(lowering.function(function, &declaration.parent))
        }
        ast::Item::TypeDecl(item) => lowering.type_or_calls(item),
        ast::Item::Const(item) => SignatureKind::Const(lowering.constant_type(item)),
        ast::Item::Test(_) => SignatureKind::Test,
        ast::Item::Effect(item) if item.alias().is_some() => {
            SignatureKind::EffectName(lowering.optional_row(item.alias().as_ref()))
        }
        ast::Item::Effect(item) => SignatureKind::Effect(derive::remote::rules::effect_operations(
            &mut lowering,
            item,
        )),
        ast::Item::Trait(item) => {
            lowering.check_members(item.members());
            SignatureKind::Trait(Trait {
                required: item.bounds().map(|bound| lowering.bound(&bound)).collect(),
                types: lowering.associated_types(item.members().as_ref()),
                members: declaration.members.clone(),
            })
        }
        ast::Item::Impl(item) => SignatureKind::Impl(lowering.implementation(item, declaration)),
        ast::Item::Extern(_) => SignatureKind::Unsupported,
    };
    let enclosing = match declaration.parent {
        Parent::Trait(item, _) | Parent::Impl(item, _) => Some(Enclosing {
            item,
            generics: lowering.outer_params,
        }),
        Parent::File | Parent::ExternBlock(_) | Parent::Derived(_) => None,
    };
    let signature = Signature {
        generics,
        enclosing,
        types: lowering.types,
        kind,
    };
    (signature, lowering.diagnostics)
}

impl Lowering<'_> {
    pub(crate) fn generics(&mut self, list: Option<&ast::GenericParams>) -> Vec<Generic> {
        let params = || list.into_iter().flat_map(ast::GenericParams::params);
        let mut generics = Vec::new();
        for param in params() {
            let Some(name) = param.name() else { continue };
            generics.push(Generic {
                name: self.symbol(&name),
                is_once: param.once().is_some(),
                bounds: param.bounds().map(|bound| self.bound(&bound)).collect(),
                node: self.node(name),
            });
        }
        generics
    }

    fn implementation(&mut self, item: &ast::Impl, declaration: &Declaration) -> Implementation {
        self.check_members(item.members());
        let target = self.optional_type(item.target().as_ref(), NodeId::ROOT);
        self.self_type = Some(target);
        self.implementation = Some(self.item);
        let name = item.trait_name();
        let node = name.as_ref().map(|name| self.node(name.syntax().clone()));
        Implementation {
            node: node.unwrap_or(NodeId::ROOT),
            of: match name {
                Some(name) => self.trait_name(&name),
                None => Err(self.missing(NodeId::ROOT)),
            },
            target,
            inside: None,
            types: self.chosen_types(item.members().as_ref()),
            members: declaration.members.clone(),
        }
    }

    fn bound(&mut self, bound: &ast::Bound) -> Bound {
        let node = self.node(bound.syntax().clone());
        let of = match bound.name() {
            Some(name) => self.trait_name(&name),
            None => Err(self.missing(node)),
        };
        let mut bindings = Vec::new();
        for binding in bound.bindings() {
            let value = self.optional_type(binding.value().as_ref(), node);
            if let Some(name) = binding.name() {
                bindings.push(Binding {
                    name: self.symbol(&name),
                    ty: value,
                    node: self.node(name),
                });
            }
        }
        Bound { of, bindings, node }
    }

    /// The type after `->`. Without one, the person is told what to write.
    fn result_type(&mut self, function: &ast::Fn) -> TypeId {
        if function.return_type().is_some()
            || lowering::has_token(function.syntax(), SyntaxKind::Arrow)
        {
            return self.optional_type(function.return_type().as_ref(), NodeId::ROOT);
        }
        let message = match types::of_result(function) {
            Some(ty) => format!(
                "a function needs the type of its result: write `-> {ty}` after the parameters"
            ),
            None => "a function needs the type of its result, as in `-> Unit`".to_owned(),
        };
        let at = function.params().map(|params| params.syntax().clone());
        let node = at.map_or(NodeId::ROOT, |at| self.node(at));
        let error = self.error(SpecRule::TYP_16, node, message);
        self.add_type(TypeRef::Error(error), NodeId::ROOT)
    }

    /// The type of a top-level `let`. Without one, the person is told what to write.
    fn constant_type(&mut self, item: &ast::Const) -> TypeId {
        if item.annotation().is_some() || lowering::has_token(item.syntax(), SyntaxKind::Colon) {
            return self.optional_type(item.annotation().as_ref(), NodeId::ROOT);
        }
        let name = item.name();
        let written = name.as_ref().map_or("limit", |name| name.text());
        let value = item.value();
        let message = match types::of_constant(value.as_ref()) {
            Ok(primitive) => return self.add_type(TypeRef::Primitive(primitive), NodeId::ROOT),
            Err(needs) => needs.message(written),
        };
        let node = name.map_or(NodeId::ROOT, |name| self.node(name));
        let error = self.error(SpecRule::TYP_16, node, message);
        self.add_type(TypeRef::Error(error), NodeId::ROOT)
    }

    pub(crate) fn function(&mut self, function: &ast::Fn, parent: &Parent) -> FunctionSignature {
        let list = function.params();
        let params = || list.iter().flat_map(ast::ParamList::params);
        self.check_unique("parameters", params().filter_map(|param| param.name()));
        let mut parameters = Vec::new();
        parameters.extend(
            list.as_ref()
                .and_then(|list| self.self_parameter(list, parent)),
        );
        for param in params() {
            let node = self.node(param.syntax().clone());
            let ty = self.optional_type(param.annotation().as_ref(), node);
            let default = param
                .default()
                .and_then(|value| self.default_value(&value, parent));
            if let Some(name) = param.name() {
                let name = self.symbol(&name);
                parameters.push(Parameter { name, ty, default });
            }
        }
        if matches!(parent, Parent::ExternBlock(_)) && function.effects().is_none() {
            let message =
                "the effects of a foreign function have to be written, even if there are none";
            let node = function.name().map_or(NodeId::ROOT, |name| self.node(name));
            self.error(SpecRule::FFI_02, node, message);
        }
        FunctionSignature {
            parameters,
            result: self.result_type(function),
            effects: self.optional_row(function.effects().as_ref()),
        }
    }

    pub(crate) fn type_declaration(&mut self, item: &ast::TypeDecl) -> SignatureKind {
        let is_opaque = item.opaque().is_some();
        if is_opaque {
            // What it consists of is nobody else's business (MOD-14).
            self.audience = Visibility::Private;
        }
        let variants: Vec<_> = item.variants().collect();
        let definition = if !variants.is_empty() {
            let names = variants.iter().filter_map(ast::Variant::name);
            self.check_unique("variants", names);
            let variants = variants.iter().filter_map(|variant| self.variant(variant));
            TypeDefinition::Sum(variants.collect())
        } else if let Some(fields) = item.fields() {
            TypeDefinition::Record(self.fields(&fields))
        } else {
            let ty = self.alias_target(item);
            if is_opaque {
                TypeDefinition::Wrapper(ty)
            } else {
                TypeDefinition::Alias(ty)
            }
        };
        let deriving = item.deriving().into_iter().flat_map(|list| list.traits());
        let derived = deriving.map(|derived| self.derived(&derived)).collect();
        SignatureKind::Type(definition, derived)
    }

    /// The type that `item` is another name for. If it is a name that does not exist, the report
    /// says how a type with one variant is written (GRM-05).
    fn alias_target(&mut self, item: &ast::TypeDecl) -> TypeId {
        let alias = item.alias();
        if let (Some(ast::Type::PathType(path)), Some(declared)) = (&alias, item.name())
            && path.arguments().is_none()
            && let Some(name) = path.name()
            && let [token] = &types::words(&name)[..]
            && token.kind() == SyntaxKind::UpperIdent
            && self.type_param(self.symbol(token)).is_none()
            && self.names.find(self.symbol(token)).is_none()
        {
            let error = self.unknown_alias_target(&declared, token);
            let node = self.node(path.syntax().clone());
            return self.add_type(TypeRef::Error(error), node);
        }
        self.optional_type(alias.as_ref(), NodeId::ROOT)
    }

    fn variant(&mut self, variant: &ast::Variant) -> Option<Variant> {
        let payload = if let Some(fields) = variant.fields() {
            Payload::Labeled(self.fields(&fields))
        } else if let Some(payload) = variant.payload() {
            Payload::Positional(payload.elements().map(|ty| self.ty(&ty)).collect())
        } else {
            Payload::Nothing
        };
        let name = variant.name()?;
        Some(Variant {
            name: self.symbol(&name),
            payload,
            node: self.node(name),
        })
    }

    fn fields(&mut self, list: &ast::FieldList) -> Vec<Field> {
        self.check_unique("fields", list.fields().filter_map(|field| field.name()));
        let mut fields = Vec::new();
        for field in list.fields() {
            let node = self.node(field.syntax().clone());
            let ty = self.optional_type(field.annotation().as_ref(), node);
            if let Some(name) = field.name() {
                fields.push(Field {
                    name: self.symbol(&name),
                    ty,
                    node: self.node(name),
                });
            }
        }
        fields
    }

    fn derived(&mut self, derived: &ast::DerivedTrait) -> Derived {
        let node = self.node(derived.syntax().clone());
        let symbols = self.names.program.symbols;
        Derived {
            of: match derived.name() {
                Some(name) => self.trait_after_deriving(&name, None),
                None => Err(self.missing(node)),
            },
            function: derived.function().map(|name| self.symbol(&name)),
            node,
            written: symbols.intern(&derive::remote::rules::written_derived(derived)),
        }
    }
}
