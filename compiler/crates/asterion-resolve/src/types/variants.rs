//! The variants of a sum type, of which the last one can take every name that the others do not have:
//! `Other(String) as _` (TYP-80).

use asterion_diag::ErrorReported;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::lowering::Lowering;
use crate::modules::names::Primitive;
use crate::signature::{Payload, Takes, TypeDefinition, Variant};
use crate::types::TypeRef;
use crate::types::outside::NameStyle;
use crate::types::outside::wire::{self, Named};

/// The proof that a mistake with `as _` was reported, if the type has one.
pub(crate) fn mistake(definition: &TypeDefinition) -> Option<ErrorReported> {
    let TypeDefinition::Sum(variants) = definition else {
        return None;
    };
    variants.iter().find_map(|it| it.takes.err())
}

impl Lowering<'_> {
    /// The variants of a sum type.
    pub(crate) fn variants(
        &mut self,
        variants: &[ast::Variant],
        styles: &[Option<NameStyle>],
    ) -> Vec<Variant> {
        self.check_unique("variants", variants.iter().filter_map(ast::Variant::name));
        // The one for all other names has none itself.
        let named = variants.iter().filter(|it| it.other_names().is_none());
        let named = named.filter_map(|variant| {
            let name = variant.name()?;
            let own = wire::own_name(variant.outside().as_ref());
            Some(Named { name, own })
        });
        self.check_outside("variants", &named.collect::<Vec<_>>(), styles);
        let mut lowered = Vec::new();
        for (position, variant) in variants.iter().enumerate() {
            let Some(mut one) = self.variant(variant, styles) else {
                continue;
            };
            if one.takes == Ok(Takes::AllOthers) && position + 1 < variants.len() {
                one.takes = Err(self.wrong_other_names(
                    variant,
                    "`as _` means every name that no other variant has, so only the last variant \
                     can have it",
                ));
            }
            lowered.push(one);
        }
        lowered
    }

    fn variant(&mut self, variant: &ast::Variant, styles: &[Option<NameStyle>]) -> Option<Variant> {
        let payload = if let Some(fields) = variant.fields() {
            Payload::Labeled(self.fields(&fields, styles))
        } else if let Some(payload) = variant.payload() {
            Payload::Positional(payload.elements().map(|ty| self.ty(&ty)).collect())
        } else {
            Payload::Nothing
        };
        let name = variant.name()?;
        let own = wire::own_name(variant.outside().as_ref());
        let takes = self.takes(variant, &payload);
        Some(Variant {
            name: self.symbol(&name),
            own_name: own.map(|own| self.names.program.symbols.intern(&own)),
            takes,
            payload,
            node: self.node(name),
        })
    }

    /// Which names a variant that holds `payload` is read from. One that takes all others has no name
    /// of its own, and holds nothing or the name that came.
    fn takes(&mut self, variant: &ast::Variant, payload: &Payload) -> Result<Takes, ErrorReported> {
        if variant.other_names().is_none() {
            return Ok(Takes::OneName);
        }
        let inside = match payload {
            Payload::Nothing => None,
            Payload::Positional(types) => Some(&types[..]),
            Payload::Labeled(_) => Some(&[][..]),
        };
        let inside = inside.map(|types| match types {
            [ty] => Some(&self.types[*ty].content),
            _ => None,
        });
        if let Some(Some(TypeRef::Error(error))) = inside {
            return Err(*error);
        }
        let problem = if variant.outside().is_some() {
            "`as _` means every name that no other variant has, so this variant cannot have a name \
             of its own as well; leave one of the two out"
        } else if inside.is_some_and(|ty| ty != Some(&TypeRef::Primitive(Primitive::String))) {
            "a variant with `as _` has no fields, or only a `String` for the name that was read, \
             as in `Other(String) as _`"
        } else {
            return Ok(Takes::AllOthers);
        };
        Err(self.wrong_other_names(variant, problem))
    }

    /// Reports what is wrong with the `as _` of a variant.
    fn wrong_other_names(&mut self, variant: &ast::Variant, problem: &str) -> ErrorReported {
        let others = variant.other_names();
        let node = others.map_or_else(|| variant.syntax().clone(), |it| it.syntax().clone());
        let node = self.node(node);
        self.error(SpecRule::TYP_80, node, problem)
    }
}
