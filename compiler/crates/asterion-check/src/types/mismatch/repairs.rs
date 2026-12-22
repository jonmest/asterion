//! Changes that give code the type that is needed, for the fixes of an editor. The notes of the
//! message say the same in words.

use asterion_diag::{Edge, Edit, Fix, Location, Report};
use asterion_resolve::{Expr, Item, Literal, ParamId, Primitive};
use asterion_span::{ItemId, NodeId};

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// The change that most likely gives the code at `node` the type `want` instead of `found`.
    pub(super) fn repair(&mut self, want: TyId, found: TyId, node: NodeId) -> Option<Fix> {
        let location = self.place(node);
        let follow = |title: String, text: String| {
            let edit = Edit::Follow { location, text };
            Some(Fix::new(title, edit))
        };
        if let (Ty::Primitive(from), Ty::Primitive(to)) =
            (self.unifier.get(found), self.unifier.get(want))
            && from.is_number()
            && to.is_number()
        {
            let call = format!("to_{}", to.name());
            let exists = self.has_conversion(*from, &call);
            return exists
                .then(|| follow(format!("write `.{call}()` after it"), format!(".{call}()")))?;
        }
        if self.unifier.is(want, Primitive::String) {
            if let Some(quoted) = self.quoted_character(node) {
                let edit = Edit::Replace {
                    location,
                    replacement: quoted.clone(),
                };
                return Some(Fix::new(format!("write it as text: `{quoted}`"), edit));
            }
            let found = self.unifier.resolve(found);
            let is_number = self.unifier.kind(found).is_some();
            let is_known = self.unifier.error_in(found).is_none()
                && !matches!(self.unifier.get(found), Ty::Variable(_));
            return if is_number || is_known && self.implements(found, "Display") {
                follow("show it as text".to_owned(), ".display()".to_owned())
            } else if is_known && self.implements(found, "Debug") {
                follow(
                    "show it as text for developers".to_owned(),
                    ".debug()".to_owned(),
                )
            } else {
                None
            };
        }
        self.repair_around(want, found, location, node)
    }

    /// A change that wraps the code, or takes the value out of what it gives.
    fn repair_around(
        &self,
        want: TyId,
        found: TyId,
        location: Location,
        node: NodeId,
    ) -> Option<Fix> {
        let name = |ty| {
            let Ty::Named(item, _) = self.unifier.get(ty) else {
                return String::new();
            };
            self.text(item.name)
        };
        let first = |ty| {
            let Ty::Named(_, inside) = self.unifier.get(ty) else {
                return None;
            };
            inside.first().copied()
        };
        let is_same = |left: Option<TyId>, right: TyId| {
            left.is_some_and(|left| self.unifier.resolve(left) == self.unifier.resolve(right))
        };
        if is_same(first(want), found) {
            let wrap = match name(want).as_str() {
                "Result" if self.can_fail(node) => {
                    let edit = Edit::Try(location);
                    return Some(Fix::new("write `try` before the call", edit));
                }
                "Option" => "Some",
                "Result" => "Ok",
                _ => return None,
            };
            let edit = |side, text: String| Edit::Insert {
                location,
                side,
                text,
            };
            let fix = Fix::new(
                format!("write `{wrap}(...)` around it"),
                edit(Edge::Before, format!("{wrap}(")),
            );
            return Some(fix.and(edit(Edge::After, ")".to_owned())));
        }
        if name(found) == "Option" && is_same(first(found), want) {
            let title = "say what to use for `None`";
            let text = ".unwrap_or(todo())".to_owned();
            return Some(Fix::new(title, Edit::Follow { location, text }));
        }
        if name(found) == "Result" && is_same(first(found), want) {
            let text = "?".to_owned();
            return Some(Fix::new(
                "write `?` after it",
                Edit::Follow { location, text },
            ));
        }
        if let Ty::Function(function) = self.unifier.get(found)
            && function.parameters.is_empty()
            && is_same(Some(function.result), want)
        {
            let text = "()".to_owned();
            return Some(Fix::new(
                "call the function",
                Edit::Follow { location, text },
            ));
        }
        None
    }

    /// Whether the module of a type of numbers has this function.
    fn has_conversion(&self, from: Primitive, name: &str) -> bool {
        let program = self.context.program();
        let module = program.modules.find(&from.module());
        let symbol = program.symbols.find(name);
        module.zip(symbol).is_some_and(|(module, name)| {
            let item = (program.trees)(module).named(name);
            item.is_some_and(|item| item.visible_to(self.item.file, program.modules))
        })
    }

    /// `"a"` for the character `'a'`.
    fn quoted_character(&self, node: NodeId) -> Option<String> {
        let mut expressions = self.body.expressions.iter();
        let found = expressions.find_map(|(_, expr)| {
            let Expr::Literal(Literal::Char(value)) = expr.content else {
                return None;
            };
            (expr.node == node).then_some(value)
        })?;
        let is_plain = !found.is_control() && !['"', '\\', '$'].contains(&found);
        is_plain.then(|| format!("\"{found}\""))
    }

    /// Offers to ask for the traits where the type parameter is declared, unless that is not in
    /// this declaration.
    pub(crate) fn with_bounds_to_add(
        &self,
        report: Report,
        parameter: ParamId,
        traits: &[ItemId],
    ) -> Report {
        let position = parameter.position();
        let is_self = position == 0
            && self
                .signature
                .enclosing
                .is_some_and(|around| self.context.declared_trait(around.item).is_some());
        let own = self.context.program().item(self.item);
        let is_derived = own.is_some_and(Item::is_derived);
        let is_hidden = traits.iter().any(|of| self.context.is_hidden(*of));
        let Some(generic) = self.signature.generics.get(position) else {
            return report;
        };
        if is_self || is_derived || is_hidden || traits.is_empty() {
            return report;
        }
        let names: Vec<_> = traits.iter().map(|of| self.text(of.name)).collect();
        let title = format!(
            "ask for `{}: {}`",
            self.text(generic.name),
            names.join(" + ")
        );
        let location = self.place(generic.node);
        let fix = Fix::new(title, Edit::Bounds { location, names });
        let imports = traits.iter().filter_map(|of| self.import_of(*of));
        report.fix(imports.fold(fix, Fix::and))
    }
}
