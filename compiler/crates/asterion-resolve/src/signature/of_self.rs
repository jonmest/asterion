//! What one function of a trait needs of a type that each implementation chooses, as in
//! `fn sum[Self.Item: Zero](local self) -> Self.Item` (TYP-104).

use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

use crate::lowering::Lowering;
use crate::signature::Generic;
use crate::source_map::Parent;
use crate::types;

/// The `Item` of `Self.Item`, if this is such a type.
fn chosen(ty: &ast::Type) -> Option<SyntaxToken> {
    let ast::Type::PathType(path) = ty else {
        return None;
    };
    let words = types::words(&path.name()?);
    let [own, item] = &words[..] else {
        return None;
    };
    let is_chosen = own.kind() == SyntaxKind::SelfTypeKw && path.arguments().is_none();
    is_chosen.then(|| item.clone())
}

impl Lowering<'_> {
    /// Such needs of a function of `parent`. Each is a type parameter that every call gives the chosen
    /// type, so what a call has to show for it is the same as for any other one.
    pub(crate) fn needs_of_self(
        &mut self,
        list: Option<&ast::GenericParams>,
        parent: &Parent,
    ) -> Vec<Generic> {
        if !matches!(parent, Parent::Trait(..) | Parent::Impl(..)) {
            self.refuse_needs_of_self(list);
            return Vec::new();
        }
        let all = || list.into_iter().flat_map(ast::GenericParams::of_self);
        let names = all().filter_map(|need| chosen(&need.of()?));
        self.check_unique("bounds for a type of `Self`", names);
        let mut needs = Vec::new();
        for need in all() {
            let node = self.node(need.syntax().clone());
            let Some(of) = need.of() else { continue };
            let Some(item) = chosen(&of) else {
                let message = "only a type that the trait declares with `type` can be in these \
                               brackets, as in `fn sum[Self.Item: Zero](local self) -> Self.Item`";
                self.error(SpecRule::TYP_104, node, message);
                continue;
            };
            let name = format!("Self.{}", item.text());
            needs.push(Generic {
                name: self.names.program.symbols.intern(&name),
                is_once: false,
                stands_for: Some(self.ty(&of)),
                bounds: self.bounds(need.bounds()),
                node,
            });
        }
        needs
    }

    /// Reports them where there is no `Self`, or where it is the type that is declared.
    pub(crate) fn refuse_needs_of_self(&mut self, list: Option<&ast::GenericParams>) {
        for need in list.into_iter().flat_map(ast::GenericParams::of_self) {
            let node = self.node(need.syntax().clone());
            let message = "only a function of a trait or an implementation can have a bound for a type of \
                           `Self`; anywhere else, a type parameter has it, as in `fn total[I: Iter[Item = \
                           T], T: Zero](items: I) -> T`";
            self.error(SpecRule::TYP_104, node, message);
        }
    }
}
