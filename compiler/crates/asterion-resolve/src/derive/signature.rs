//! How a derived implementation looks from outside.

use asterion_diag::{Diagnostics, ErrorReported};
use asterion_span::{ItemId, NodeId, Symbol, SymbolTable};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::lowering::Lowering;
use crate::modules::names::{Definition, Names, Primitive};
use crate::signature::{
    Bound, Enclosing, FunctionSignature, Implementation, Parameter, Signature, SignatureKind,
};
use crate::source_map::{Declaration, Derivation};
use crate::types::{ParamId, Row, TypeId, TypeRef};

/// A trait that can be derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Derivable {
    Eq,
    Ord,
    Debug,
    /// Only for `opaque` types, which do not need a function for it. For others, this is a mistake.
    Display,
}

impl Derivable {
    const ALL: [Self; 4] = [Self::Eq, Self::Ord, Self::Debug, Self::Display];

    /// The trait with this name.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|this| this.name() == name)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Eq => "Eq",
            Self::Ord => "Ord",
            Self::Debug => "Debug",
            Self::Display => "Display",
        }
    }

    /// The name of its only function.
    pub(crate) fn function(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ord => "compare",
            Self::Debug => "debug",
            Self::Display => "display",
        }
    }
}

/// The names of the parameters of the function.
pub(crate) fn parameters(of: Derivable, symbols: &SymbolTable) -> Vec<Symbol> {
    let names: &[&str] = match of {
        Derivable::Eq | Derivable::Ord => &["self", "other"],
        Derivable::Debug | Derivable::Display => &["self"],
    };
    names.iter().map(|name| symbols.intern(name)).collect()
}

/// A type or trait of the prelude, even if the module hides it.
pub(crate) fn in_prelude(names: &Names<'_>, name: &str) -> Option<ItemId> {
    match names.find_in_prelude(names.program.symbols.intern(name))? {
        Definition::Type(item) | Definition::Trait(item) => Some(item),
        Definition::Module(_)
        | Definition::Function(_)
        | Definition::Const(_)
        | Definition::Effect(_)
        | Definition::Primitive(_)
        | Definition::Array
        | Definition::Error(_) => None,
    }
}

/// The signature of a derived implementation, or of the function in it.
pub(crate) fn signature(
    declaration: &Declaration,
    derivation: &Derivation,
    mut lowering: Lowering<'_>,
) -> (Signature, Diagnostics) {
    let node = lowering.node(derivation.syntax.syntax().clone());
    let of = lowering.derived_trait(declaration, derivation, node);
    // The type itself reports what is wrong with its type parameters.
    let list = declaration.syntax.generics();
    let mut generics = lowering.reported_elsewhere(|lowering| lowering.generics(list.as_ref()));
    for generic in &mut generics {
        // [TYP-35]
        generic.is_once = false;
        generic.bounds = vec![Bound {
            of,
            bindings: Vec::new(),
            node,
        }];
    }
    let parameters = (0..generics.len()).map(|position| TypeRef::Param(ParamId::new(position)));
    let parameters = parameters.map(|parameter| lowering.add_type(parameter, node));
    let target = TypeRef::Named(derivation.ty, parameters.collect());
    let target = lowering.add_type(target, node);
    let kind = if let (Some(written), Some(_)) = (derivation.of, derivation.implementation) {
        let result = match written {
            Derivable::Eq => TypeRef::Primitive(Primitive::Bool),
            Derivable::Debug | Derivable::Display => TypeRef::Primitive(Primitive::String),
            Derivable::Ord => match (in_prelude(&lowering.names, "Ordering"), of) {
                (Some(ordering), _) => TypeRef::Named(ordering, Box::default()),
                (None, Err(error)) => TypeRef::Error(error),
                (None, Ok(_)) => TypeRef::Error(lowering.missing(node)),
            },
        };
        let names = self::parameters(written, lowering.names.program.symbols).into_iter();
        SignatureKind::Function(FunctionSignature {
            parameters: names.map(|name| Parameter { name, ty: target }).collect(),
            result: lowering.add_type(result, node),
            effects: Row::default(),
        })
    } else {
        SignatureKind::Impl(Implementation {
            of,
            node,
            target,
            inside: lowering.inside(&declaration.syntax),
            types: Vec::new(),
            members: declaration.members.clone(),
        })
    };
    let outer = generics.len();
    let enclosing = derivation.implementation.map(|item| Enclosing {
        item,
        generics: outer,
    });
    let signature = Signature {
        generics,
        enclosing,
        types: lowering.types,
        kind,
    };
    (signature, lowering.diagnostics)
}

impl Lowering<'_> {
    /// The trait, which has to be the one of the prelude.
    pub(crate) fn derived_trait(
        &mut self,
        declaration: &Declaration,
        derivation: &Derivation,
        node: NodeId,
    ) -> Result<ItemId, ErrorReported> {
        let name = derivation.syntax.name();
        let of = self.reported_elsewhere(|lowering| match name {
            Some(name) => lowering.trait_name(&name),
            None => Err(lowering.missing(node)),
        })?;
        // An `opaque` type can pass on every trait (MOD-17).
        let Some(written) = derivation.of else {
            return Ok(of);
        };
        let name = written.name();
        let problem = if in_prelude(&self.names, name) != Some(of) {
            format!(
                "only the trait `{name}` of the prelude can be derived, and this is another one"
            )
        } else if is_alias(&declaration.syntax) {
            "an alias has all implementations of its type already".to_owned()
        } else if written == Derivable::Display {
            "text for people cannot be generated, so write `impl Display for ...`".to_owned()
        } else {
            return Ok(of);
        };
        let error = self.error(SpecRule::TYP_24, node, problem);
        if derivation.implementation.is_some() {
            // The implementation reports it.
            self.diagnostics = Diagnostics::default();
        }
        Err(error)
    }

    /// The type that an `opaque` type wraps.
    fn inside(&mut self, syntax: &ast::Item) -> Option<TypeId> {
        let ast::Item::TypeDecl(item) = syntax else {
            return None;
        };
        if !is_wrapper(item) {
            return None;
        }
        let inside = item.alias();
        // The type itself reports what is wrong with it.
        Some(
            self.reported_elsewhere(|lowering| {
                lowering.optional_type(inside.as_ref(), NodeId::ROOT)
            }),
        )
    }
}

/// Whether the type wraps another: `opaque type A = B`
pub(crate) fn is_wrapper(item: &ast::TypeDecl) -> bool {
    item.opaque().is_some() && item.fields().is_none() && item.variants().next().is_none()
}

/// `type A = B`
fn is_alias(syntax: &ast::Item) -> bool {
    let ast::Item::TypeDecl(item) = syntax else {
        return false;
    };
    item.opaque().is_none() && item.fields().is_none() && item.variants().next().is_none()
}

/// The type parameters in the name of an implementation: `[A, B]`.
pub(crate) fn names_of(generics: Option<&ast::GenericParams>) -> String {
    let params = generics.into_iter().flat_map(ast::GenericParams::params);
    let names = params.filter_map(|param| param.name());
    let names: Vec<_> = names.map(|name| name.text().to_owned()).collect();
    if names.is_empty() {
        return String::new();
    }
    format!("[{}]", names.join(","))
}
