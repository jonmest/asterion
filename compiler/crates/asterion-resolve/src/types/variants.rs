//! The variants of a sum type, of which the last one can take every name that the others do not have:
//! `Other(String) as _` (TYP-80).

use asterion_diag::ErrorReported;
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};

use crate::lowering::Lowering;
use crate::modules::names::Primitive;
use crate::signature::{Payload, Takes, TypeDefinition, Variant};
use crate::types::TypeRef;
use crate::types::outside::{self, Named, Style};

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
        style: Option<Style>,
    ) -> Vec<Variant> {
        self.check_unique("variants", variants.iter().filter_map(ast::Variant::name));
        // The one for all other names has none itself.
        let named = variants.iter().filter(|it| it.other_names().is_none());
        let named = named.filter_map(|variant| {
            let name = variant.name()?;
            let outside = outside::name(style, &name, variant.outside().as_ref());
            Some(Named { name, outside })
        });
        self.check_outside("variants", &named.collect::<Vec<_>>());
        let mut lowered = Vec::new();
        for (position, variant) in variants.iter().enumerate() {
            let Some(mut one) = self.variant(variant, style) else {
                continue;
            };
            if one.takes == Ok(Takes::AllOthers) && position + 1 < variants.len() {
                one.takes = Err(self.wrong_other_names(
                    variant,
                    "a variant with `as _` takes every name that the others do not have, so there \
                     is only one, and it is the last variant",
                ));
            }
            lowered.push(one);
        }
        lowered
    }

    fn variant(&mut self, variant: &ast::Variant, style: Option<Style>) -> Option<Variant> {
        let payload = if let Some(fields) = variant.fields() {
            Payload::Labeled(self.fields(&fields, style))
        } else if let Some(payload) = variant.payload() {
            Payload::Positional(payload.elements().map(|ty| self.ty(&ty)).collect())
        } else {
            Payload::Nothing
        };
        let name = variant.name()?;
        let outside = outside::name(style, &name, variant.outside().as_ref());
        let takes = self.takes(variant, &payload);
        Some(Variant {
            name: self.symbol(&name),
            outside: self.names.program.symbols.intern(&outside),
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
            "a variant with `as _` takes every name that the others do not have, so it has no name \
             of its own; leave one of the two out"
        } else if inside.is_some_and(|ty| ty != Some(&TypeRef::Primitive(Primitive::String))) {
            "a variant with `as _` holds nothing, or the name that came, as in `Other(String) as _`"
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
