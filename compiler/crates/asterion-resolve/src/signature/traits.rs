//! Where a signature names traits: bounds, implementations, and `deriving`. A name for several traits is
//! replaced by the traits that it stands for (TYP-101).

use asterion_diag::ErrorReported;
use asterion_span::{ItemId, NodeId};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::derive::signature::{self, Derivable};
use crate::lowering::Lowering;
use crate::signature::{Binding, Bound, Derived, Implementation, Trait};
use crate::source_map::{self, Declaration};
use crate::types::outside::Outside;

impl Lowering<'_> {
    pub(crate) fn trait_declaration(
        &mut self,
        item: &ast::Trait,
        declaration: &Declaration,
    ) -> Trait {
        self.check_members(item.members());
        Trait {
            required: self.bounds(item.bounds()),
            types: self.associated_types(item.members().as_ref()),
            members: declaration.members.clone(),
        }
    }

    pub(crate) fn implementation(
        &mut self,
        item: &ast::Impl,
        declaration: &Declaration,
    ) -> Implementation {
        self.check_members(item.members());
        let target = self.optional_type(item.target().as_ref(), NodeId::ROOT);
        self.self_type = Some(target);
        self.implementation = Some(self.item);
        let name = item.trait_name();
        let node = name.as_ref().map(|name| self.node(name.syntax().clone()));
        let node = node.unwrap_or(NodeId::ROOT);
        Implementation {
            node,
            of: match name {
                Some(name) => self.implemented_trait(item, &name, node),
                None => Err(self.missing(NodeId::ROOT)),
            },
            target,
            inside: None,
            types: self.chosen_types(item.members().as_ref()),
            members: declaration.members.clone(),
        }
    }

    /// The trait of an implementation, which is one trait and not a name for several.
    fn implemented_trait(
        &mut self,
        item: &ast::Impl,
        name: &ast::TypeName,
        node: NodeId,
    ) -> Result<ItemId, ErrorReported> {
        let of = self.trait_name(name)?;
        let Some(parts) = self.names.program.trait_names.parts(of) else {
            return Ok(of);
        };
        let target = item.target();
        let target = target.map_or_else(String::new, |target| {
            source_map::without_spaces(target.syntax())
        });
        let parts = parts.iter().filter_map(|part| part.ok());
        let parts: Vec<_> = parts
            .map(|part| format!("`impl {} for {target}`", self.text(part.name)))
            .collect();
        let name = self.text(of.name);
        let message = format!(
            "`{name}` is a name for several traits, and a type implements each of them: write {}",
            listed(&parts)
        );
        Err(self.error(SpecRule::TYP_101, node, message))
    }

    /// Bounds after a `:`, each with one trait.
    pub(crate) fn bounds(&mut self, bounds: impl Iterator<Item = ast::Bound>) -> Vec<Bound> {
        let mut lowered = Vec::new();
        for bound in bounds {
            let one = self.bound(&bound);
            let named = self.names.program.trait_names;
            let Some(parts) = one.of.ok().and_then(|of| named.parts(of)) else {
                lowered.push(one);
                continue;
            };
            if let (Some(fixed), Ok(of)) = (one.bindings.first(), one.of) {
                let (name, fixed) = (self.text(of.name), *fixed);
                let ty = self.text(fixed.name);
                let message = format!(
                    "`{name}` is a name for several traits and has no `{ty}`; fix it at the trait \
                     that has it, as in `{name} + Iter[Item = i32]`"
                );
                self.error(SpecRule::TYP_101, fixed.node, message);
            }
            lowered.extend(parts.iter().map(|of| Bound {
                of: *of,
                bindings: Vec::new(),
                node: one.node,
            }));
        }
        lowered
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

    /// The traits after `deriving`, in the order of the text.
    pub(crate) fn all_derived(&mut self, item: &ast::TypeDecl) -> Vec<Derived> {
        let list = item.deriving().into_iter().flat_map(|list| list.traits());
        let mut all = Vec::new();
        for syntax in list {
            let one = self.derived(&syntax, item);
            let named = self.names.program.trait_names;
            let Some(parts) = one.of.ok().and_then(|of| named.parts(of)) else {
                all.push(one);
                continue;
            };
            let name = one.of.ok().map(|of| of.name);
            let parts = parts.iter().map(|of| {
                let part = Derived {
                    of: *of,
                    name,
                    ..one
                };
                self.with_what_is_written(part, item)
            });
            let parts: Vec<Derived> = parts.collect();
            let is_checked = |part: &Derived| part.writes.is_some_and(Derivable::is_checked);
            if one.function.is_some() && !parts.iter().any(is_checked) {
                let message = format!(
                    "no trait that `{}` stands for has a function in parentheses; only `Decode` and \
                     `FromColumn` have one, as in `Decode(parse)`",
                    name.map_or_else(String::new, |name| self.text(name))
                );
                self.error(SpecRule::TYP_101, one.node, message);
            }
            // The function belongs to the traits that can have one (MOD-21).
            all.extend(parts.into_iter().map(|part| Derived {
                function: part.function.filter(|_| is_checked(&part)),
                ..part
            }));
        }
        all
    }

    fn derived(&mut self, derived: &ast::DerivedTrait, item: &ast::TypeDecl) -> Derived {
        let node = self.node(derived.syntax().clone());
        let symbols = self.names.program.symbols;
        let one = Derived {
            of: match derived.name() {
                Some(name) => self.trait_name(&name),
                None => Err(self.missing(node)),
            },
            name: None,
            function: derived.function().map(|name| self.symbol(&name)),
            outside: Outside::of(derived, symbols),
            uses_names: false,
            node,
            written: symbols.intern(&written_derived(derived)),
            writes: None,
        };
        self.with_what_is_written(one, item)
    }

    /// The same with what the compiler writes for the trait.
    fn with_what_is_written(&self, derived: Derived, item: &ast::TypeDecl) -> Derived {
        let writes = derived.of.ok();
        let writes = writes.and_then(|of| signature::derivable(&self.names, of));
        Derived {
            uses_names: writes.is_some_and(|of| of.uses_names_of(item)),
            writes,
            ..derived
        }
    }
}

/// Joins texts as `a, b, and c`.
fn listed(texts: &[String]) -> String {
    match texts {
        [] => String::new(),
        [only] => only.clone(),
        [first, second] => format!("{first} and {second}"),
        [first @ .., last] => format!("{}, and {last}", first.join(", ")),
    }
}

/// The trait after `deriving` as it is written, without comments, such as `Encode` or
/// `Decode(parse, names: "camelCase")`.
fn written_derived(derived: &ast::DerivedTrait) -> String {
    let name = derived.name().map_or_else(String::new, |name| {
        let tokens = asterion_syntax::descendant_tokens(name.syntax());
        let tokens = tokens.filter(|token| !token.kind().is_trivia());
        tokens.map(|token| token.text().to_owned()).collect()
    });
    let names = derived.names().map(|name| name.text().to_owned());
    let settings = derived.settings().filter_map(|setting| {
        let label = setting.label()?;
        let text = setting.text().map(|text| text.syntax().text().to_string());
        let word = setting.word().map(|word| word.text().to_owned());
        Some(format!("{}: {}", label.text(), text.or(word)?))
    });
    let inside: Vec<_> = names.chain(settings).collect();
    if inside.is_empty() {
        name
    } else {
        format!("{name}({})", inside.join(", "))
    }
}
