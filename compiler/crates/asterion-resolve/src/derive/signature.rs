//! How a derived implementation looks from outside.

use asterion_diag::{Diagnostics, ErrorReported};
use asterion_span::{ItemId, NodeId, Symbol, SymbolTable};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::derive::form;
use crate::lowering::Lowering;
use crate::modules::names::{Definition, Names, Primitive};
use crate::signature::{
    Bound, Enclosing, FunctionSignature, Implementation, Parameter, Signature, SignatureKind,
};
use crate::source_map::{Declaration, Derivation};
use crate::types::{EffectRef, ParamId, Row, TypeId, TypeRef};

/// A trait that can be derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Derivable {
    Eq,
    Ord,
    Debug,
    /// Only for `opaque` types, which do not need a function for it. For others, this is a mistake.
    Display,
    /// `Encode` of `std/json`.
    Encode,
    /// `Decode` of `std/json`.
    Decode,
    /// `FromRow` of `std/postgres`, only for records.
    FromRow,
    /// `Arguments` of `std/args`.
    Arguments,
    /// `ToAttribute` of `std/dynamo`, which is written as `Encode` is.
    ToAttribute,
    /// `FromAttribute` of `std/dynamo`, which is written as `Decode` is.
    FromAttribute,
}

/// The module with `Json` and the traits for it.
pub(crate) const JSON: &str = "std/json";

/// The module with the rows of a database and the trait for them.
pub(crate) const POSTGRES: &str = "std/postgres";

/// The module with the options of a program and the trait for them.
pub(crate) const ARGS: &str = "std/args";

/// The module with the attributes of a database and the traits for them.
pub(crate) const DYNAMO: &str = "std/dynamo";

impl Derivable {
    const ALL: [Self; 10] = [
        Self::Eq,
        Self::Ord,
        Self::Debug,
        Self::Display,
        Self::Encode,
        Self::Decode,
        Self::FromRow,
        Self::Arguments,
        Self::ToAttribute,
        Self::FromAttribute,
    ];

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
            Self::Encode => "Encode",
            Self::Decode => "Decode",
            Self::FromRow => "FromRow",
            Self::Arguments => "Arguments",
            Self::ToAttribute => "ToAttribute",
            Self::FromAttribute => "FromAttribute",
        }
    }

    /// The module of the trait, or `None` for the prelude.
    pub(crate) fn module(self) -> Option<&'static str> {
        match self {
            Self::Eq | Self::Ord | Self::Debug | Self::Display => None,
            Self::Encode | Self::Decode => Some(JSON),
            Self::FromRow => Some(POSTGRES),
            Self::Arguments => Some(ARGS),
            Self::ToAttribute | Self::FromAttribute => Some(DYNAMO),
        }
    }

    /// The name of its only function.
    pub(crate) fn function(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ord => "compare",
            Self::Debug => "debug",
            Self::Display => "display",
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::FromRow => "from_row",
            Self::Arguments => "reader",
            Self::ToAttribute => "to_attribute",
            Self::FromAttribute => "from_attribute",
        }
    }

    /// Whether an `opaque` type names a function that checks what is read (MOD-21).
    pub(crate) fn is_checked(self) -> bool {
        matches!(self, Self::Decode | Self::FromAttribute)
    }
}

/// What a name after `deriving` stands for: itself, or both halves of `Codec`.
pub(crate) fn parts(name: &str) -> &'static [Option<Derivable>] {
    if name == CODEC {
        &[Some(Derivable::Encode), Some(Derivable::Decode)]
    } else {
        &[None]
    }
}

/// The name after `deriving` that stands for `Encode` and `Decode` together.
const CODEC: &str = "Codec";

/// The name after `deriving` that only an effect can have (PRG-20).
const REMOTE: &str = "Remote";

/// The names of the parameters of the function.
pub(crate) fn parameters(of: Derivable, symbols: &SymbolTable) -> Vec<Symbol> {
    let names: &[&str] = match of {
        Derivable::Eq | Derivable::Ord => &["self", "other"],
        Derivable::Debug | Derivable::Display | Derivable::Encode | Derivable::ToAttribute => {
            &["self"]
        }
        Derivable::Decode => &["json"],
        Derivable::FromRow => &["row"],
        Derivable::Arguments => &[],
        Derivable::FromAttribute => &["attribute"],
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

/// A public declaration of a module of the library, even if the module does not import it.
pub(crate) fn in_library(names: &Names<'_>, module: &str, name: &str) -> Option<ItemId> {
    let file = names.program.modules.find(module)?;
    let name = names.program.symbols.intern(name);
    Some((names.program.trees)(file).named(name)?.id)
}

/// The function of `std/postgres` that reads a column of a row.
pub(crate) fn column(names: &Names<'_>) -> Option<ItemId> {
    in_library(names, POSTGRES, "column")
}

/// The trait that `deriving` means.
pub(crate) fn home(names: &Names<'_>, of: Derivable) -> Option<ItemId> {
    match of.module() {
        Some(module) => in_library(names, module, of.name()),
        None => in_prelude(names, of.name()),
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
        // [TYP-35] The bounds of the type itself stay, because the type needs them (TYP-20).
        generic.is_once = false;
        generic.bounds.push(Bound {
            of,
            bindings: Vec::new(),
            node,
        });
    }
    let parameters = (0..generics.len()).map(|position| TypeRef::Param(ParamId::new(position)));
    let parameters = parameters.map(|parameter| lowering.add_type(parameter, node));
    let target = TypeRef::Named(derivation.ty, parameters.collect());
    let target = lowering.add_type(target, node);
    let kind = if let (Some(written), Some(_)) = (derivation.of, derivation.implementation) {
        let place = Place { target, node, of };
        SignatureKind::Function(lowering.derived_function(written, place))
    } else {
        SignatureKind::Impl(Implementation {
            of,
            node,
            target,
            // What the compiler writes is not passed on from the type inside.
            inside: match derivation.of {
                Some(_) => None,
                None => lowering.inside(&declaration.syntax),
            },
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

/// The type with `deriving`, and the place of the trait.
#[derive(Clone, Copy)]
struct Place {
    target: TypeId,
    node: NodeId,
    /// The trait, or the proof that a problem with it was reported.
    of: Result<ItemId, ErrorReported>,
}

impl Lowering<'_> {
    /// The signature of the function that the compiler writes for a trait.
    fn derived_function(&mut self, of: Derivable, place: Place) -> FunctionSignature {
        let Place {
            target,
            node,
            of: stated,
        } = place;
        let type_of = |lowering: &mut Self, found: Option<ItemId>| match (found, stated) {
            (Some(item), _) => TypeRef::Named(item, Box::default()),
            (None, Err(error)) => TypeRef::Error(error),
            (None, Ok(_)) => TypeRef::Error(lowering.missing(node)),
        };
        let library_type = |lowering: &mut Self, module: &str, name: &str| {
            let found = in_library(&lowering.names, module, name);
            let ty = type_of(lowering, found);
            lowering.add_type(ty, node)
        };
        let mut effects = Row::default();
        let (taken, result) = match of {
            Derivable::Eq => (
                target,
                self.add_type(TypeRef::Primitive(Primitive::Bool), node),
            ),
            Derivable::Debug | Derivable::Display => (
                target,
                self.add_type(TypeRef::Primitive(Primitive::String), node),
            ),
            Derivable::Ord => {
                let ordering = type_of(self, in_prelude(&self.names, "Ordering"));
                (target, self.add_type(ordering, node))
            }
            Derivable::Encode => (target, library_type(self, JSON, "Json")),
            Derivable::Decode => {
                let error = library_type(self, JSON, "DecodeError");
                effects = self.failing_with(error, node);
                (library_type(self, JSON, "Json"), target)
            }
            Derivable::FromRow => {
                let error = library_type(self, POSTGRES, "DatabaseError");
                effects = self.failing_with(error, node);
                (library_type(self, POSTGRES, "Row"), target)
            }
            Derivable::Arguments => (target, self.reader(place)),
            Derivable::ToAttribute => (target, library_type(self, DYNAMO, "Attribute")),
            Derivable::FromAttribute => {
                let error = library_type(self, JSON, "DecodeError");
                effects = self.failing_with(error, node);
                (library_type(self, DYNAMO, "Attribute"), target)
            }
        };
        let names = parameters(of, self.names.program.symbols).into_iter();
        FunctionSignature {
            parameters: names
                .map(|name| Parameter {
                    name,
                    ty: taken,
                    default: None,
                })
                .collect(),
            result,
            effects,
        }
    }

    /// `Reader[Options]` of `std/args`.
    fn reader(&mut self, place: Place) -> TypeId {
        let Place { target, node, of } = place;
        let reader = match (in_library(&self.names, ARGS, "Reader"), of) {
            (Some(item), _) => TypeRef::Named(item, Box::new([target])),
            (None, Err(error)) => TypeRef::Error(error),
            (None, Ok(_)) => TypeRef::Error(self.missing(node)),
        };
        self.add_type(reader, node)
    }

    /// `Fail[error]`
    fn failing_with(&mut self, error: TypeId, node: NodeId) -> Row {
        let fail = self.names.program.symbols.intern("Fail");
        match self.names.find_in_prelude(fail) {
            Some(Definition::Effect(effect)) => Row {
                effects: Box::new([EffectRef {
                    effect,
                    arguments: Box::new([error]),
                    node,
                }]),
                ..Row::default()
            },
            _ => Row {
                error: Some(self.missing(node)),
                ..Row::default()
            },
        }
    }

    /// The trait, which has to be the one of the prelude or of the module in `Derivable::module`.
    pub(crate) fn derived_trait(
        &mut self,
        declaration: &Declaration,
        derivation: &Derivation,
        node: NodeId,
    ) -> Result<ItemId, ErrorReported> {
        let name = derivation.syntax.name();
        let of = self.reported_elsewhere(|lowering| match name {
            Some(name) => lowering.trait_after_deriving(&name, derivation.part),
            None => Err(lowering.missing(node)),
        })?;
        // An `opaque` type can pass on every trait (MOD-17).
        let Some(written) = derivation.of else {
            return Ok(of);
        };
        let name = written.name();
        let problem = if home(&self.names, written) != Some(of) {
            let module = written
                .module()
                .map_or("the prelude".to_owned(), |it| format!("`{it}`"));
            format!("only the trait `{name}` of {module} can be derived, and this is another one")
        } else if form::is_alias(&declaration.syntax) {
            "an alias has all implementations of its type already".to_owned()
        } else if written == Derivable::Display {
            "text for people cannot be generated, so write `impl Display for ...`".to_owned()
        } else if written == Derivable::FromRow && !form::is_open_record(&declaration.syntax) {
            "a row is read as a record that is not `opaque`, whose fields are the columns"
                .to_owned()
        } else if written == Derivable::Arguments && form::is_opaque(&declaration.syntax) {
            "arguments are read as a type that is not `opaque`; write `impl Arguments for ...` with \
             `args.value`, which can check the value"
                .to_owned()
        } else {
            self.checking_function(declaration, derivation, node)?;
            return Ok(of);
        };
        let error = self.error(SpecRule::TYP_24, node, problem);
        if derivation.implementation.is_some() {
            // The implementation reports it.
            self.diagnostics = Diagnostics::default();
        }
        Err(error)
    }

    /// The trait that a name after `deriving` means. `Encode`, `Decode`, and `Codec` mean the
    /// traits of `std/json`, `FromRow` that of `std/postgres`, `Arguments` that of `std/args`, and
    /// `ToAttribute` and `FromAttribute` those of `std/dynamo`, if the module has no such name of its
    /// own (TYP-39, PRG-28, PRG-32, PRG-52).
    /// `part` is the half of `Codec` that is asked for. Without it, `Codec` gives `Decode`, which is
    /// the half that can have a function.
    pub(crate) fn trait_after_deriving(
        &mut self,
        name: &ast::TypeName,
        part: Option<Derivable>,
    ) -> Result<ItemId, ErrorReported> {
        let tokens = asterion_syntax::descendant_tokens(name.syntax());
        let words: Vec<_> = tokens.filter(|token| !token.kind().is_trivia()).collect();
        let text = match &words[..] {
            [word] => word.text(),
            _ => return self.trait_name(name),
        };
        let stated = if text == CODEC {
            part.or(Some(Derivable::Decode))
        } else {
            Derivable::named(text).filter(|of| of.module().is_some())
        };
        let own = self.names.find(self.names.program.symbols.intern(text));
        if text == REMOTE && own.is_none() {
            let message = "`Remote` can be derived only for an effect, for which it writes the \
                           calls between two programs";
            return Err(self.error(SpecRule::TYP_24, self.node(name.syntax().clone()), message));
        }
        match stated.and_then(|of| home(&self.names, of)) {
            Some(found) if own.is_none() => Ok(found),
            _ => self.trait_name(name),
        }
    }

    /// The function in `Decode(parse)`, which an `opaque` type needs and no other type has
    /// (MOD-21).
    pub(crate) fn checking_function(
        &mut self,
        declaration: &Declaration,
        derivation: &Derivation,
        node: NodeId,
    ) -> Result<Option<ItemId>, ErrorReported> {
        let ast::Item::TypeDecl(item) = &declaration.syntax else {
            return Ok(None);
        };
        let Some(of) = derivation.of.filter(|of| of.is_checked()) else {
            return Ok(None);
        };
        let of = of.name();
        let is_opaque = item.opaque().is_some();
        let function = derivation.syntax.function();
        let problem = match (&function, is_opaque) {
            (None, false) => return Ok(None),
            (None, true) => format!(
                "name the function of this module that checks the values, as in `{of}(parse)`"
            ),
            (Some(_), false) => format!(
                "only an `opaque` type names a function that checks its values; write `{of}`"
            ),
            (Some(name), true) => {
                let found = self
                    .names
                    .own
                    .find(self.names.program.symbols.intern(name.text()));
                match found {
                    Some(Definition::Function(found)) if found.file == declaration.id.file => {
                        return Ok(Some(found));
                    }
                    _ => format!("this module has no function `{}`", name.text()),
                }
            }
        };
        let error = self.error(SpecRule::MOD_21, node, problem);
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
        if !form::is_wrapper(item) {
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
