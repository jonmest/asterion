//! `echo` and `todo`, for code that is still being worked on (PRG-77).

use asterion_diag::Report;
use asterion_resolve::{Expr, ExprId, LocalId, PackageId, Primitive};
use asterion_span::ItemId;
use asterion_spec::SpecRule;

use crate::checked::Unfinished;
use crate::checker::Checker;
use crate::code::effects::scopes::Allowed;
use crate::context::Context;
use crate::types::mismatch::Want;
use crate::types::ty::TyId;

/// A call of `todo`, with what code in its place can be.
pub(crate) struct Todo {
    /// The name `todo` in the call.
    function: ExprId,
    /// The type that the code around it needs.
    ty: Option<TyId>,
    /// The variables that can be used there.
    visible: Vec<LocalId>,
    /// The effects that code there can have.
    allowed: Allowed,
}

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
    /// Notes a call of `todo`, for the warning about it.
    pub(crate) fn note_todo(&mut self, id: ExprId, want: Option<Want>) {
        let Expr::Call { function, .. } = self.body.expressions[id].content else {
            return;
        };
        if let Expr::Function(item) = self.body.expressions[function].content
            && self.context.is_todo(item)
        {
            self.todos.push(Todo {
                function,
                ty: want.map(|want| want.ty),
                visible: self.visible.clone(),
                allowed: self.allowed_here(),
            });
        }
    }

    /// Warns about each use of `echo` and `todo`, and keeps where it is: a build refuses them.
    pub(crate) fn warn_about_unfinished(&mut self) {
        let modules = self.context.program().modules;
        if modules.package_of(self.item.file) == PackageId::LIBRARY {
            return;
        }
        let uses = self.found.functions.iter();
        let uses: Vec<_> = uses.map(|at| (at.id, at.used.item, at.used.node)).collect();
        for (id, item, node) in uses {
            let place = self.place(node);
            let report = if self.context.is_echo(item) {
                let message = "`echo` is only for finding a mistake: remove it before you run \
                               `asterion build`";
                Report::new(SpecRule::PRG_77, place, message)
            } else if self.context.is_todo(item) {
                let todo = self.todos.iter().find(|todo| todo.function == id);
                let needed = todo.and_then(|todo| self.needed_type(todo));
                let needed = needed.map_or(String::new(), |ty| format!(" and should be `{ty}`"));
                let message =
                    format!("this code is not written yet{needed}, and the program stops here");
                let report = Report::new(SpecRule::PRG_77, place, message);
                match todo {
                    Some(todo) => self.with_what_is_there(report, todo),
                    None => report,
                }
            } else {
                continue;
            };
            let name = item.name;
            self.found.unfinished.push(Unfinished { name, node });
            self.diagnostics.warning(report);
        }
    }

    /// The type of the code that takes the place of `todo()`, if the code around it says one.
    fn needed_type(&self, todo: &Todo) -> Option<String> {
        let ty = todo.ty?;
        let is_never = self.unifier.is(ty, Primitive::Never);
        let text = (!is_never).then(|| self.writer().text(ty));
        // Nothing says it if there is only `_`.
        text.filter(|text| text != "_")
    }

    /// Adds the variables and the effects that the code can use.
    fn with_what_is_there(&self, mut report: Report, todo: &Todo) -> Report {
        let writer = self.writer();
        let mut names = Vec::new();
        for local in todo.visible.iter().rev() {
            let Some(name) = self.written_name(*local) else {
                continue;
            };
            let name = self.text(name);
            // A later variable hides an earlier one of the same name.
            if names.contains(&name) {
                continue;
            }
            if let Some(ty) = self.found.locals.get(local) {
                report = report.note(format!("`{name}` is `{}`", writer.text(*ty)));
            }
            names.push(name);
        }
        match self.allowed_text(&todo.allowed) {
            Some(effects) => report.note(effects),
            None => report,
        }
    }
}
