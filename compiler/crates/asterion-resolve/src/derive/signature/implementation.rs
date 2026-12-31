//! How a derived implementation looks from outside.

use asterion_diag::{Diagnostics, ErrorReported};
use asterion_span::{ItemId, NodeId};
use asterion_spec::library::Known;
use asterion_spec::{SpecRule, deriving};
use asterion_syntax::ast::{self, AstNode};

use crate::derive::form;
use crate::derive::functions::Place;
use crate::derive::signature::derivable::REMOTE;
use crate::derive::signature::{Derivable, DerivedFunction};
use crate::lowering::Lowering;
use crate::modules::item_tree::{ItemKind, Visibility};
use crate::modules::names::{Definition, Names};
use crate::signature::{Bound, Enclosing, Implementation, Signature, SignatureKind};
use crate::source_map::{self, Declaration, Derivation};
use crate::types::{Outside, ParamId, TypeId, TypeRef};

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

/// What the code that `deriving` writes names in a module of the library, even if the module of the
/// type does not import it.
pub(crate) fn in_library(names: &Names<'_>, module: &str, name: &str) -> Option<ItemId> {
    declared_in(names, deriving::written(module, name)?)
}

/// A declaration of the library, if the program was compiled with its module.
pub(crate) fn declared_in(names: &Names<'_>, known: Known) -> Option<ItemId> {
    let file = names.program.modules.find(known.module)?;
    let name = names.program.symbols.intern(known.name);
    Some(names.program.given(file, name)?.item.id)
}

/// The trait that `deriving` means.
pub(crate) fn home(names: &Names<'_>, of: Derivable) -> Option<ItemId> {
    match of.module() {
        Some(module) => {
            let name = of.name();
            declared_in(names, Known { module, name })
        }
        None => in_prelude(names, of.name()),
    }
}

impl Names<'_> {
    /// What `name` means after `deriving` in a module that has no such name: a trait of the library that
    /// the compiler writes, or a name for several traits from the module of one of these.
    #[must_use]
    pub fn after_deriving(&self, name: &str) -> Option<ItemId> {
        if let Some(of) = Derivable::named(name) {
            return of.module().and_then(|_| home(self, of));
        }
        let program = &self.program;
        let symbol = program.symbols.intern(name);
        let modules = Derivable::ALL.iter().filter_map(|of| of.module());
        let mut found = modules.filter_map(|module| {
            let given = program.given(program.modules.find(module)?, symbol)?;
            let is_for_all = given.visibility == Visibility::Public;
            (is_for_all && given.item.kind == ItemKind::TraitAlias).then_some(given.item.id)
        });
        found.next()
    }

    /// All that the library has for `deriving` without an import, apart from the traits of the
    /// prelude. Those that the compiler writes are first.
    #[must_use]
    pub fn all_after_deriving(&self) -> Vec<ItemId> {
        let program = &self.program;
        let own = Derivable::ALL.iter().filter(|of| of.module().is_some());
        let mut found: Vec<_> = own.filter_map(|of| home(self, *of)).collect();
        for of in Derivable::ALL {
            let file = of.module().and_then(|module| program.modules.find(module));
            let given = file.map_or_else(Vec::new, |file| program.all_given(file));
            for given in given {
                let is_for_all = given.visibility == Visibility::Public;
                let is_several = given.item.kind == ItemKind::TraitAlias;
                if is_for_all && is_several && !found.contains(&given.item.id) {
                    found.push(given.item.id);
                }
            }
        }
        found
    }
}

/// What the compiler writes for the trait `of` after `deriving`, if it can write it.
pub(crate) fn derivable(names: &Names<'_>, of: ItemId) -> Option<Derivable> {
    let written = Derivable::named(&names.program.text(of.name))?;
    (home(names, written) == Some(of)).then_some(written)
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
            DerivedFunction::Main | DerivedFunction::Shape => {
                lowering.derived_function(written, place)
            }
            DerivedFunction::Parts => lowering.parts_function(place),
            DerivedFunction::Hash => lowering.hash_function(place),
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
        let of = match (derivation.part, derivation.syntax.name()) {
            (Some(part), _) => part,
            (None, Some(name)) => {
                self.reported_elsewhere(|lowering| lowering.trait_after_deriving(&name))?
            }
            (None, None) => {
                return Err(self.reported_elsewhere(|lowering| lowering.missing(node)));
            }
        };
        // An `opaque` type can pass on every trait (MOD-17).
        let Some(written) = derivation.of else {
            return Ok(of);
        };
        // The trait that brought it has the messages about the type.
        if written == Derivable::Shaped {
            let found = home(&self.names, written).filter(|_| !form::is_alias(&declaration.syntax));
            return found.ok_or_else(|| self.reported_elsewhere(|lowering| lowering.missing(node)));
        }
        let name = written.name();
        let symbols = self.names.program.symbols;
        let outside = Outside::of(&derivation.syntax, symbols);
        let problem = if home(&self.names, written) != Some(of) {
            let module = written
                .module()
                .map_or("the prelude".to_owned(), |it| format!("`{it}`"));
            format!("only the trait `{name}` of {module} can be derived, and this is another one")
        } else if form::is_alias(&declaration.syntax) {
            "an alias has all implementations of its type already".to_owned()
        } else if written == Derivable::Display {
            "text for people cannot be generated, so write `impl Display for ...`".to_owned()
        } else if let Some(problem) = form::not_a_row(&declaration.syntax, written) {
            problem.to_owned()
        } else if let Some(problem) = form::not_one_value(&declaration.syntax, written) {
            problem.to_owned()
        } else if let Some(problem) =
            form::not_with_other_names(&declaration.syntax, written, outside)
        {
            return Err(self.refused(derivation, problem.rule, node, problem.message));
        } else if written == Derivable::Arguments && form::is_opaque(&declaration.syntax) {
            "arguments are read as a type that is not `opaque`; write `impl Arguments for ...` with \
             `args.value`, which can check the value"
                .to_owned()
        } else if written == Derivable::Arbitrary && form::is_opaque(&declaration.syntax) {
            "values that are made up could break what an `opaque` type promises, so write \
             `impl Arbitrary for ...`"
                .to_owned()
        } else if let ast::Item::TypeDecl(item) = &declaration.syntax
            && written.is_tagged()
            && form::no_form(item, outside, symbols).is_some()
        {
            // The type reports it, once for both halves.
            return Err(self.reported_elsewhere(|lowering| lowering.missing(node)));
        } else {
            self.checking_function(declaration, derivation, node)?;
            return Ok(of);
        };
        Err(self.refused(derivation, SpecRule::TYP_24, node, problem))
    }

    /// Reports why a trait cannot be derived, once: for a function in the implementation, the
    /// implementation reports it.
    fn refused(
        &mut self,
        derivation: &Derivation,
        rule: SpecRule,
        node: NodeId,
        problem: String,
    ) -> ErrorReported {
        let error = self.error(rule, node, problem);
        if derivation.implementation.is_some() {
            self.diagnostics = Diagnostics::default();
        }
        error
    }

    /// The trait that a name after `deriving` means, or the name for several traits. `Encode` and
    /// `Decode` mean the traits of `std/encoding`, `FromRow`, `ToRow`, `FromColumn`, and `ToSql` those of
    /// `std/database`, `Arguments` that of `std/system/args`, and `Arbitrary` that of `std/testing`, if the
    /// module has no such name of its own (TYP-39, PRG-28, PRG-52, MOD-25). A name for several traits
    /// that one of these modules has beside them, as `Codec`, needs no import either.
    pub(crate) fn trait_after_deriving(
        &mut self,
        name: &ast::TypeName,
    ) -> Result<ItemId, ErrorReported> {
        let tokens = asterion_syntax::descendant_tokens(name.syntax());
        let words: Vec<_> = tokens.filter(|token| !token.kind().is_trivia()).collect();
        let text = match &words[..] {
            [word] => word.text(),
            _ => return self.trait_name(name),
        };
        if self
            .names
            .find(self.names.program.symbols.intern(text))
            .is_some()
        {
            return self.trait_name(name);
        }
        if text == REMOTE {
            let message = "`Remote` can be derived only for an effect, for which it writes the \
                           calls between two programs";
            return Err(self.error(SpecRule::TYP_24, self.node(name.syntax().clone()), message));
        }
        match self.names.after_deriving(text) {
            Some(found) => Ok(found),
            None => self.trait_name(name),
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
        if !derivation.of.is_some_and(Derivable::is_checked) {
            return Ok(None);
        }
        let of = derivation.syntax.name();
        let of = of.map_or_else(String::new, |of| source_map::without_spaces(of.syntax()));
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
        Err(self.refused(derivation, SpecRule::MOD_21, node, problem))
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
