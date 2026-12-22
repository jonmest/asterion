//! How a derived implementation looks from outside.

use asterion_diag::{Diagnostics, ErrorReported};
use asterion_span::{ItemId, NodeId, Symbol, SymbolTable};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use super::functions::Place;
use crate::derive::form;
use crate::lowering::Lowering;
use crate::modules::names::{Definition, Names};
use crate::signature::{Bound, Enclosing, Implementation, Signature, SignatureKind};
use crate::source_map::{Declaration, Derivation};
use crate::types::{ParamId, TypeId, TypeRef};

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
    /// `FromRow` of `std/database`, only for records.
    FromRow,
    /// `FromColumn` of `std/database/types`, only for `opaque` types around another and for sum
    /// types whose variants all hold nothing.
    FromColumn,
    /// `ToPart` of `std/database`, only for sum types whose variants all hold nothing. Those around
    /// another type pass it on.
    ToPart,
    /// `Arguments` of `std/args`.
    Arguments,
    /// `FromCsv` of `std/csv`, only for records.
    FromCsv,
    /// `FromField` of `std/csv`, only for sum types whose variants all hold nothing.
    FromField,
    /// `ToAttribute` of `std/dynamo`, which is written as `Encode` is.
    ToAttribute,
    /// `FromAttribute` of `std/dynamo`, which is written as `Decode` is.
    FromAttribute,
    /// `Arbitrary` of `std/property`.
    Arbitrary,
}

/// A function that the compiler writes for a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DerivedFunction {
    /// The one that `Derivable::function` names.
    Main,
    /// `shape` of `Decode`: what the type is read from (TYP-39).
    Shape,
    /// `is_text` of `Encode`, only for a sum type whose variants all hold nothing (TYP-26).
    IsText,
    /// `debug_parts` of `Debug`: the value as data (TYP-50).
    Parts,
}

impl DerivedFunction {
    pub(crate) fn name(self, of: Derivable) -> &'static str {
        match self {
            Self::Main => of.function(),
            Self::Shape => "shape",
            Self::IsText => "is_text",
            Self::Parts => "debug_parts",
        }
    }
}

/// The module with `Json` and the traits for it.
pub(crate) const JSON: &str = "std/json";

/// The module with the data that `Debug` makes of a value.
pub(crate) const DEBUG: &str = "std/debug";

/// The module with the rows of a database and the trait for them.
pub(crate) const DATABASE: &str = "std/database";

/// The module with the values of a database and the trait for a column.
pub(crate) const DATABASE_TYPES: &str = "std/database/types";

/// The module with the options of a program and the trait for them.
pub(crate) const ARGS: &str = "std/args";

/// The module with the rows of CSV and the trait for them.
pub(crate) const CSV: &str = "std/csv";

/// The module with the attributes of a database and the traits for them.
pub(crate) const DYNAMO: &str = "std/dynamo";

/// The module with the trait for values that are made up for tests.
pub(crate) const PROPERTY: &str = "std/property";

impl Derivable {
    const ALL: &[Self] = &[
        Self::Eq,
        Self::Ord,
        Self::Debug,
        Self::Display,
        Self::Encode,
        Self::Decode,
        Self::FromRow,
        Self::FromColumn,
        Self::ToPart,
        Self::Arguments,
        Self::FromCsv,
        Self::FromField,
        Self::ToAttribute,
        Self::FromAttribute,
        Self::Arbitrary,
    ];

    /// The trait with this name.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|this| this.name() == name)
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
            Self::FromColumn => "FromColumn",
            Self::ToPart => "ToPart",
            Self::Arguments => "Arguments",
            Self::FromCsv => "FromCsv",
            Self::FromField => "FromField",
            Self::ToAttribute => "ToAttribute",
            Self::FromAttribute => "FromAttribute",
            Self::Arbitrary => "Arbitrary",
        }
    }

    /// The module of the trait, or `None` for the prelude.
    pub(crate) fn module(self) -> Option<&'static str> {
        match self {
            Self::Eq | Self::Ord | Self::Debug | Self::Display => None,
            Self::Encode | Self::Decode => Some(JSON),
            Self::FromRow | Self::ToPart => Some(DATABASE),
            Self::FromColumn => Some(DATABASE_TYPES),
            Self::Arguments => Some(ARGS),
            Self::FromCsv | Self::FromField => Some(CSV),
            Self::ToAttribute | Self::FromAttribute => Some(DYNAMO),
            Self::Arbitrary => Some(PROPERTY),
        }
    }

    /// The functions that the compiler writes for it, if they fit the type.
    pub(crate) fn functions(self) -> &'static [DerivedFunction] {
        match self {
            Self::Decode => &[DerivedFunction::Main, DerivedFunction::Shape],
            Self::Encode => &[DerivedFunction::Main, DerivedFunction::IsText],
            Self::Debug => &[DerivedFunction::Main, DerivedFunction::Parts],
            Self::Eq
            | Self::Ord
            | Self::Display
            | Self::FromRow
            | Self::FromColumn
            | Self::ToPart
            | Self::Arguments
            | Self::FromCsv
            | Self::FromField
            | Self::ToAttribute
            | Self::FromAttribute
            | Self::Arbitrary => &[DerivedFunction::Main],
        }
    }

    /// The name of the function that the trait is there for.
    pub(crate) fn function(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ord => "compare",
            Self::Debug => "debug",
            Self::Display => "display",
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::FromRow => "from_row",
            Self::FromColumn => "from_column",
            Self::ToPart => "to_part",
            Self::Arguments => "reader",
            Self::FromCsv => "from_csv",
            Self::FromField => "from_field",
            Self::ToAttribute => "to_attribute",
            Self::FromAttribute => "from_attribute",
            Self::Arbitrary => "arbitrary",
        }
    }

    /// Whether what is written for a variant has its name in `type` (TYP-26).
    fn is_tagged(self) -> bool {
        matches!(
            self,
            Self::Encode | Self::Decode | Self::ToAttribute | Self::FromAttribute
        )
    }

    /// Whether an `opaque` type names a function that checks what is read (MOD-21).
    pub(crate) fn is_checked(self) -> bool {
        matches!(self, Self::Decode | Self::FromAttribute | Self::FromColumn)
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
        Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::ToPart
        | Derivable::ToAttribute => &["self"],
        Derivable::Decode => &["json"],
        Derivable::FromRow | Derivable::FromCsv => &["row"],
        Derivable::FromColumn => &["cell"],
        Derivable::FromField => &["text"],
        Derivable::Arguments | Derivable::Arbitrary => &[],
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
        SignatureKind::Function(match derivation.function {
            DerivedFunction::Main => lowering.derived_function(written, place),
            DerivedFunction::Shape => lowering.shape_function(place),
            DerivedFunction::IsText => lowering.is_text_function(place),
            DerivedFunction::Parts => lowering.parts_function(place),
        })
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

impl Lowering<'_> {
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
        } else if matches!(written, Derivable::FromRow | Derivable::FromCsv)
            && !form::is_open_record(&declaration.syntax)
        {
            "a row is read as a record that is not `opaque`, whose fields are the columns"
                .to_owned()
        } else if let Some(problem) = form::not_one_value(&declaration.syntax, written) {
            problem.to_owned()
        } else if written == Derivable::Arguments && form::is_opaque(&declaration.syntax) {
            "arguments are read as a type that is not `opaque`; write `impl Arguments for ...` with \
             `args.value`, which can check the value"
                .to_owned()
        } else if written == Derivable::Arbitrary && form::is_opaque(&declaration.syntax) {
            "values that are made up could break what an `opaque` type promises, so write \
             `impl Arbitrary for ...`"
                .to_owned()
        } else if let Some(variant) = form::variant_with_type(&declaration.syntax)
            && written.is_tagged()
        {
            format!(
                "the name of the variant is written as `type`, so `{variant}` cannot have a field \
                 `type`; give the field another name"
            )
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
    /// traits of `std/json`, `FromRow` and `ToPart` those of `std/database`, `FromColumn` that of
    /// `std/database/types`, `FromCsv` and `FromField` those of `std/csv`,
    /// `Arguments` that of `std/args`, and `ToAttribute` and `FromAttribute` those of `std/dynamo`, and
    /// `Arbitrary` that of `std/property`, if the module has no such name of its own (TYP-39, PRG-28,
    /// PRG-32, PRG-50, PRG-52, MOD-25).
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
