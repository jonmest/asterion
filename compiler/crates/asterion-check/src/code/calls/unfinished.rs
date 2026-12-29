//! `echo` and `todo`, for code that is still being worked on (PRG-77).

use asterion_diag::Report;
use asterion_resolve::PackageId;
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checked::{Unfinished, UnfinishedKind};
use crate::checker::Checker;
use crate::context::Context;

impl Context<'_> {
    /// Whether this is `echo` of the prelude (PRG-77).
    #[must_use]
    pub fn is_echo(&self, function: ItemId) -> bool {
        self.prelude_function("echo") == Some(function)
    }

    /// Whether this is `todo` of the prelude (PRG-77).
    pub(crate) fn is_todo(&self, function: ItemId) -> bool {
        self.prelude_function("todo") == Some(function)
    }
}

impl Checker<'_, '_> {
    /// Warns about each use of `echo` and `todo`, and keeps where it is: a build refuses them.
    pub(crate) fn warn_about_unfinished(&mut self) {
        let modules = self.context.program().modules;
        if modules.package_of(self.item.file) == PackageId::LIBRARY {
            return;
        }
        let uses = self
            .found
            .functions
            .iter()
            .map(|at| (at.used.item, at.used.node));
        let uses: Vec<_> = uses.collect();
        for (item, node) in uses {
            let message = if self.context.is_echo(item) {
                "`echo` is for finding a mistake, and has to go before the program is built"
            } else if self.context.is_todo(item) {
                "this still has to be written, and the program stops here"
            } else {
                continue;
            };
            let kind = UnfinishedKind::Function(item.name);
            self.found.unfinished.push(Unfinished { kind, node });
            let report = Report::new(SpecRule::PRG_77, self.place(node), message);
            self.diagnostics.warning(report);
        }
    }
}
