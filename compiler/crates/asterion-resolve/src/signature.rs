//! What other code needs to know about a declaration (TYP-16).

use asterion_diag::{Diagnostics, ErrorReported, Report};
use asterion_span::{Arena, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxToken;
use asterion_syntax::ast::{self, AstNode};

use crate::code::tree::Located;
use crate::lowering::{Lowering, SELF_TYPE};
use crate::modules::item_tree::Visibility;
use crate::modules::names::Names;
use crate::source_map::{Declaration, Member, Parent};
use crate::types;
use crate::types::{ParamId, Row, TypeId, TypeRef};

/// A declaration without its code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    /// The type parameters.
    pub generics: Vec<Generic>,
    /// All types in the signature.
    pub types: Arena<Located<TypeRef>>,
    /// The part that depends on what is declared.
    pub kind: SignatureKind,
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
    /// Names for several effects, which the checker does not support yet.
    Unsupported,
}

/// A trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    /// The traits that a type needs as well (TYP-36).
    pub required: Vec<Bound>,
    /// Its functions. Their first type parameter is `Self`.
    pub members: Vec<Member>,
}

/// An implementation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Implementation {
    /// The trait.
    pub of: Result<ItemId, ErrorReported>,
    /// The type.
    pub target: TypeId,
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

/// `Item = i32` in a bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// The associated type.
    pub name: Symbol,
    /// What it has to be.
    pub ty: TypeId,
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

/// An operation of an effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operation {
    /// Its name.
    pub name: Symbol,
    /// Its parameters, result, and effects.
    pub function: FunctionSignature,
    /// Its place.
    pub node: NodeId,
}

/// A parameter of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parameter {
    /// Its name.
    pub name: Symbol,
    /// Its type.
    pub ty: TypeId,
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
    let item = names.program.item(declaration.id);
    lowering.audience = item.map_or(Visibility::Private, |item| item.visibility);
    let generics = lowering.all_generics(declaration);
    let kind = match &declaration.syntax {
        ast::Item::Fn(function) => {
            SignatureKind::Function(lowering.function(function, &declaration.parent))
        }
        ast::Item::TypeDecl(item) => lowering.type_declaration(item),
        ast::Item::Const(item) => {
            SignatureKind::Const(lowering.optional_type(item.annotation().as_ref(), NodeId::ROOT))
        }
        ast::Item::Test(_) => SignatureKind::Test,
        ast::Item::Effect(item) if item.alias().is_some() => SignatureKind::Unsupported,
        ast::Item::Effect(item) => SignatureKind::Effect(lowering.operations(item.members())),
        ast::Item::Trait(item) => {
            lowering.check_members(item.members());
            SignatureKind::Trait(Trait {
                required: item.bounds().map(|bound| lowering.bound(&bound)).collect(),
                members: declaration.members.clone(),
            })
        }
        ast::Item::Impl(item) => {
            lowering.check_members(item.members());
            SignatureKind::Impl(Implementation {
                of: match item.trait_name() {
                    Some(name) => lowering.trait_name(&name),
                    None => Err(lowering.missing(NodeId::ROOT)),
                },
                target: lowering.optional_type(item.target().as_ref(), NodeId::ROOT),
                members: declaration.members.clone(),
            })
        }
        ast::Item::Extern(_) => SignatureKind::Unsupported,
    };
    let signature = Signature {
        generics,
        types: lowering.types,
        kind,
    };
    (signature, lowering.diagnostics)
}

impl Lowering<'_> {
    /// The type parameters of a declaration, after those of the trait or implementation around it.
    fn all_generics(&mut self, declaration: &Declaration) -> Vec<Generic> {
        let names = |list: Option<&ast::GenericParams>| -> Vec<SyntaxToken> {
            let params = list.into_iter().flat_map(ast::GenericParams::params);
            params.filter_map(|param| param.name()).collect()
        };
        let outer = declaration.outer_generics();
        let own = declaration.syntax.generics();
        let outer_names = names(outer.as_ref());
        self.check_unique("type parameters", names(own.as_ref()));
        for name in names(own.as_ref()) {
            if let Some(first) = outer_names.iter().find(|first| first.text() == name.text()) {
                let message = format!(
                    "the implementation already has a type parameter called `{}`",
                    name.text()
                );
                let report = Report::new(SpecRule::MOD_29, self.place(self.node(name)), message);
                let first = self.place(self.node(first.clone()));
                self.diagnostics.error(report.label(first, "this one"));
            }
        }
        let own_params = self.type_params.split_off(self.outer_params);
        let mut generics = self.reported_elsewhere(|lowering| lowering.generics(outer.as_ref()));
        self.type_params.extend(own_params);
        if let Parent::Trait(parent, _) = declaration.parent {
            let node = NodeId::ROOT;
            generics.push(Generic {
                name: self.names.program.symbols.intern(SELF_TYPE),
                is_once: false,
                bounds: vec![Bound {
                    of: Ok(parent),
                    bindings: Vec::new(),
                    node,
                }],
                node,
            });
        }
        generics.extend(self.generics(own.as_ref()));
        generics
    }

    fn generics(&mut self, list: Option<&ast::GenericParams>) -> Vec<Generic> {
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
                });
            }
        }
        Bound { of, bindings, node }
    }

    fn function(&mut self, function: &ast::Fn, parent: &Parent) -> FunctionSignature {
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
            if let Some(name) = param.name() {
                let name = self.symbol(&name);
                parameters.push(Parameter { name, ty });
            }
        }
        FunctionSignature {
            parameters,
            result: self.optional_type(function.return_type().as_ref(), NodeId::ROOT),
            effects: self.optional_row(function.effects().as_ref()),
        }
    }

    /// `self`, which only the first parameter of a function in a trait or implementation can be.
    fn self_parameter(&mut self, list: &ast::ParamList, parent: &Parent) -> Option<Parameter> {
        let own = list.self_param()?;
        let node = self.node(own.syntax().clone());
        let self_type = match parent {
            Parent::Trait(..) => TypeRef::Param(ParamId::new(0)),
            Parent::Impl(..) => self.types[self.self_type?].content.clone(),
            Parent::File | Parent::ExternBlock => {
                let message = "only functions in traits and implementations have `self`";
                self.error(SpecRule::TYP_19, node, message);
                return None;
            }
        };
        let later = list.syntax().children().skip(1);
        for later in later.filter_map(ast::SelfParam::cast) {
            let node = self.node(later.syntax().clone());
            let message = "`self` is always the first parameter";
            self.error(SpecRule::TYP_19, node, message);
        }
        let mut ty = self.add_type(self_type, node);
        let modes = types::modes(own.syntax());
        if !modes.is_empty() {
            ty = self.add_type(TypeRef::WithModes(modes, ty), node);
        }
        Some(Parameter {
            name: self.names.program.symbols.intern("self"),
            ty,
        })
    }

    fn type_declaration(&mut self, item: &ast::TypeDecl) -> SignatureKind {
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
            let ty = self.optional_type(item.alias().as_ref(), NodeId::ROOT);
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
        Derived {
            of: match derived.name() {
                Some(name) => self.trait_name(&name),
                None => Err(self.missing(node)),
            },
            function: derived.function().map(|name| self.symbol(&name)),
            node,
        }
    }

    fn operations(&mut self, list: Option<ast::MemberList>) -> Vec<Operation> {
        let list = list.into_iter().flat_map(|list| list.functions());
        let functions: Vec<ast::Fn> = list.collect();
        let names = functions.iter().filter_map(ast::Fn::name);
        self.check_unique("operations", names);
        let mut operations = Vec::new();
        for function in &functions {
            let Some(name) = function.name() else {
                continue;
            };
            let node = self.node(name.clone());
            if function.generics().is_some() {
                let message = "operations with type parameters are not supported yet";
                self.error(SpecRule::EFF_01, node, message);
                continue;
            }
            operations.push(Operation {
                name: self.symbol(&name),
                function: self.function(function, &Parent::File),
                node,
            });
        }
        operations
    }

    /// Checks what can be seen without looking into the functions of a trait or implementation.
    fn check_members(&mut self, list: Option<ast::MemberList>) {
        let Some(list) = list else { return };
        let names = list.functions().filter_map(|function| function.name());
        let names: Vec<SyntaxToken> = names.collect();
        self.check_unique("functions", names);
        if let Some(ty) = list.types().next() {
            let node = self.node(ty.syntax().clone());
            let message = "associated types are not supported yet";
            self.error(SpecRule::TYP_34, node, message);
        }
    }
}
