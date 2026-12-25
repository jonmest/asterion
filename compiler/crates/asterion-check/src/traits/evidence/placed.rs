//! The functions of the library that stop the program on behalf of their caller (MODE-26).

use asterion_resolve::{Expr, PackageId, Visibility};
use asterion_span::{ItemId, UnorderedMap};

use crate::checked::{Evidence, Placed, Use};
use crate::checker::Checker;
use crate::found::PlacedAt;
use crate::traits::search::Search;

impl Checker<'_, '_> {
    /// Notes the calls of functions of the standard library that stop the program on behalf of
    /// their caller, such as `expect`, so that the message says where the call is (MODE-26). Such
    /// a function has a twin in the same file, with the name of the function and `_at` after it,
    /// and the place as its first parameter. The twin has the same type parameters, and only its
    /// module can use it: a function that programs can call is another one, such as `transaction_at`.
    ///
    /// The twin of a function with a body in a trait, such as `Ord.clamp`, is a function `_clamp_at` of
    /// its module, which nothing else calls. It counts if the implementation is known and has no
    /// function of its own, and if the type has the other traits that the twin asks for, such as `Debug`
    /// for the message.
    pub(super) fn note_placed_library_calls(&mut self) {
        let modules = self.context.program().modules;
        if modules.package_of(self.item.file) == PackageId::LIBRARY {
            return;
        }
        // A function that is called by name is used by the expression of its name, and the twin
        // belongs to the call.
        let mut calls = UnorderedMap::default();
        for (call, expr) in self.body.expressions.iter() {
            if let Expr::Call { function, .. } = &expr.content {
                calls.insert(*function, call);
            }
        }
        let uses = self.found.functions.iter();
        let uses = uses.filter(|at| modules.package_of(at.used.item.file) == PackageId::LIBRARY);
        let uses: Vec<_> = uses.map(|at| (at.id, at.used.clone())).collect();
        for (id, used) in uses {
            let name = self.text(used.item.name);
            let twin = match name.split_once('.') {
                Some((_, function)) => self.twin_of_trait_function(&used, function),
                None => self
                    .private_function(used.item, &format!("{name}_at"))
                    .map(|item| Use { item, ..used }),
            };
            if let Some(twin) = twin {
                self.found.placed.push(PlacedAt {
                    id: calls.get(&id).copied().unwrap_or(id),
                    placed: Placed::Library(twin),
                });
            }
        }
    }

    /// Notes that each hole stops the program as `todo()` does, and says where it is (TYP-18).
    pub(super) fn note_holes(&mut self) {
        let todo = self.context.prelude_function("todo");
        let Some(item) = todo.and_then(|todo| self.private_function(todo, "todo_at")) else {
            return;
        };
        for (id, expr) in self.body.expressions.iter() {
            if matches!(expr.content, Expr::Hole(_)) {
                self.found.placed.push(PlacedAt {
                    id,
                    placed: Placed::Library(Use {
                        item,
                        arguments: Box::default(),
                        evidence: Box::default(),
                        node: expr.node,
                    }),
                });
            }
        }
    }

    /// The function `name` in the module of `beside`, if only this module can use it.
    fn private_function(&self, beside: ItemId, name: &str) -> Option<ItemId> {
        let program = self.context.program();
        let item = ItemId {
            file: beside.file,
            name: program.symbols.find(name)?,
            earlier_duplicates: 0,
        };
        let found = program.item(item)?;
        (found.visibility == Visibility::Private).then_some(item)
    }

    /// The use of the twin of a function with a body in a trait.
    fn twin_of_trait_function(&mut self, used: &Use, function: &str) -> Option<Use> {
        let item = self.private_function(used.item, &format!("_{function}_at"))?;
        let Evidence::Implementation { item: of, .. } = used.evidence.first()? else {
            return None;
        };
        let mut members = self
            .context
            .implementation(*of)?
            .implementation
            .members
            .iter();
        if members.any(|member| self.text(member.name) == function) {
            return None;
        }
        let ty = *used.arguments.first()?;
        let wanted = (self.context.signatures)(item)?.generics.first()?;
        let mut evidence = Vec::new();
        let bounds = wanted.bounds.iter().filter_map(|bound| bound.of.ok());
        for of in bounds {
            let search = Search::new(self.context, self.signature, &mut self.unifier).find(ty, of);
            evidence.push(search.ok().filter(|found| *found != Evidence::Error)?);
        }
        Some(Use {
            item,
            arguments: used.arguments.clone(),
            evidence: evidence.into(),
            node: used.node,
        })
    }
}
