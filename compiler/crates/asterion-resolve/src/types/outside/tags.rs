//! The name of a variant outside of the program (TYP-102), names that a type does not have (TYP-103), and
//! types that have no form there (TYP-26).

use asterion_spec::SpecRule;
use asterion_syntax::SyntaxToken;
use asterion_syntax::ast::{self, AstNode};

use crate::code::literals;
use crate::derive::form::{self, NoForm};
use crate::derive::signature::Derivable;
use crate::lowering::Lowering;
use crate::signature::Derived;
use crate::types::outside::settings::{self, Outside};

impl Lowering<'_> {
    /// Whether `tag` after a trait says something, if it is there.
    pub(super) fn tag_fits(
        &mut self,
        item: &ast::TypeDecl,
        syntax: &ast::DerivedTrait,
        derived: &[Derived],
    ) -> bool {
        // The parser has reported one that is no text.
        let Some(tag) = syntax.setting("tag") else {
            return true;
        };
        let Some(text) = tag.text() else {
            return false;
        };
        let text = literals::plain_text(&text).unwrap_or_default();
        let message = if !self.is_one_of(syntax, derived, Derivable::is_tagged) {
            format!(
                "`{}` writes no field with the name of a variant, so `tag` has no meaning here; it \
                 stands after `Encode`, `Decode`, or `Codec`",
                settings::name_in(syntax)
            )
        } else if item.variants().next().is_none() {
            "`tag` is the field with the name of the variant, and this type has no variants"
                .to_owned()
        } else if text.is_empty() || text.contains(char::is_control) {
            "the name after `tag:` is empty or has a character that cannot be shown, such as the \
             end of a line"
                .to_owned()
        } else {
            return true;
        };
        let node = self.node(tag.syntax().clone());
        self.error(SpecRule::TYP_102, node, message);
        false
    }

    /// Whether `unknown` after a trait says something, if it is there.
    pub(super) fn unknown_fits(
        &mut self,
        item: &ast::TypeDecl,
        syntax: &ast::DerivedTrait,
        derived: &[Derived],
    ) -> bool {
        let Some(unknown) = syntax.setting("unknown") else {
            return true;
        };
        // The parser has reported another word.
        if unknown.word().is_none() {
            return false;
        }
        let is_read = |of| of == Derivable::Decode;
        let has_fields = item.fields().is_some() || !form::is_a_name(item, syntax);
        let message = if !self.is_one_of(syntax, derived, is_read) {
            format!(
                "`{}` meets no names that the type does not have, so `unknown` has no meaning \
                 here; it stands after `Decode` or `Codec`",
                settings::name_in(syntax)
            )
        } else if has_fields {
            return true;
        } else {
            "a value of this type is no object outside, so it has no names that could be ignored"
                .to_owned()
        };
        let node = self.node(unknown.syntax().clone());
        self.error(SpecRule::TYP_103, node, message);
        false
    }

    /// Whether the name after `deriving` stands for a trait of which `is_it` holds. One that could not be
    /// found is reported already.
    fn is_one_of(
        &self,
        syntax: &ast::DerivedTrait,
        derived: &[Derived],
        is_it: impl Fn(Derivable) -> bool,
    ) -> bool {
        let node = self.node(syntax.syntax().clone());
        let mut own = derived.iter().filter(|one| one.node == node);
        own.any(|one| one.of.is_err() || one.writes.is_some_and(&is_it))
    }

    /// Reports, once, why a type has no form outside if a derived trait would need one.
    pub(super) fn check_forms(&mut self, item: &ast::TypeDecl, derived: &[Derived]) {
        let tagged = |one: &&Derived| one.writes.is_some_and(Derivable::is_tagged);
        let Some(first) = derived.iter().find(tagged) else {
            return;
        };
        let symbols = self.names.program.symbols;
        let Some(problem) = form::no_form(item, first.outside, symbols) else {
            return;
        };
        let (rule, message) = match problem {
            NoForm::NamelessValue { variant, example } => (
                SpecRule::TYP_26,
                format!(
                    "`{variant}` holds a value without a name, and no other program could know \
                     what it is called outside; give it a name, as in `{example}`"
                ),
            ),
            NoForm::NoTag { variant } => {
                let name = item.name();
                let name = name.as_ref().map_or("this type", SyntaxToken::text);
                (
                    SpecRule::TYP_102,
                    format!(
                        "a value of `{name}` is an object outside, because `{variant}` holds \
                         something, and the name of the variant needs a field there; write what \
                         this field is called, as in `{}`",
                        self.with_a_tag(derived, first)
                    ),
                )
            }
            NoForm::TagIsAField { variant } => (
                SpecRule::TYP_102,
                format!(
                    "the name of the variant stands in the field `{}`, so `{variant}` cannot have \
                     a field with this name outside; give one of the two another name",
                    first
                        .outside
                        .tag
                        .map_or_else(String::new, |tag| self.text(tag))
                ),
            ),
        };
        self.error(rule, first.node, message);
    }

    /// The derived traits for formats with a `tag`, which they do not have yet.
    fn with_a_tag(&self, derived: &[Derived], first: &Derived) -> String {
        let symbols = self.names.program.symbols;
        let of = |of| derived.iter().find(|one| one.writes == Some(of));
        let tag = Some(symbols.intern("type"));
        if let [Some(writing), Some(reading)] = [Derivable::Encode, Derivable::Decode].map(of) {
            let outside = Outside {
                tag,
                ..reading.outside
            };
            return self.with_the_same([writing, reading], outside);
        }
        let function = first.function.map(|function| self.text(function));
        let name = first.writes.map_or("", Derivable::name);
        let outside = Outside {
            tag,
            ..first.outside
        };
        settings::form(name, function.as_deref(), outside, symbols)
    }
}
