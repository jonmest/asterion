//! What stands after the name of an effect and a dot: an operation, or what `deriving (Remote)` wrote
//! (EXP-40, PRG-20).

use asterion_diag::{Edit, ErrorReported, Hint, Report};
use asterion_span::ItemId;
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxToken;

use crate::code::body::BodyLowering;
use crate::code::tree::Expr;
use crate::derive::remote::short;
use crate::modules::elsewhere::Written;
use crate::modules::item_tree::ItemKind;
use crate::modules::names;

impl BodyLowering<'_> {
    /// Resolves an operation, or a function in the module that declares the effect.
    pub(super) fn function_of_effect(&mut self, effect: ItemId, function: &SyntaxToken) -> Expr {
        let name = self.base.symbol(function);
        let item = self.base.names.program.item(effect);
        let operations = match item.map(|item| &item.kind) {
            Some(ItemKind::Effect(operations)) => &operations[..],
            _ => &[],
        };
        if operations.contains(&name) {
            return Expr::Operation { effect, name };
        }
        if let Some(written) = self.written_for(effect, function) {
            return written;
        }
        if let Some(error) = self.short_form_without_api(effect, function) {
            return Expr::Error(error);
        }
        let (text, owner) = (function.text(), self.base.text(effect.name));
        if let Some(ItemKind::EffectAlias) = item.map(|item| &item.kind) {
            let node = self.base.node(function.clone());
            let message = format!(
                "`{owner}` is a name for several effects, and has no operations of its own: \
                 write the effect that has `{text}`"
            );
            return Expr::Error(self.base.error(SpecRule::EFF_37, node, message));
        }
        let program = self.base.names.program;
        let beside = program.functions_named(effect, name, self.base.item.file);
        if let Some(beside) = beside.first() {
            return Expr::Error(self.report_no_operation(effect, beside.id, function));
        }
        let missing = format!("the effect `{owner}` has no operation called `{text}`");
        let home = program.modules.place_of(effect);
        let base = &mut self.base;
        match base.item_of_module(home, function, &missing, operations) {
            Ok(_) => {
                let node = base.node(function.clone());
                Expr::Error(base.error(SpecRule::EXP_40, node, missing))
            }
            Err(error) => Expr::Error(error),
        }
    }

    /// Reports `Files.read_text(path)`, where `read_text` only uses the effect: a handler does not answer it.
    fn report_no_operation(
        &mut self,
        effect: ItemId,
        beside: ItemId,
        function: &SyntaxToken,
    ) -> ErrorReported {
        let program = self.base.names.program;
        let from = self.base.item.file;
        let (name, owner) = (function.text(), self.base.text(effect.name));
        let Written {
            text: written,
            import,
            edit,
        } = self.base.names.written(beside, from);
        let path = program.import_path(beside, from);
        let of_module = match path.filter(|_| written.contains('.')) {
            Some(path) => format!(" of `{path}`"),
            None => String::new(),
        };
        let whole = function.parent().map_or_else(
            || self.base.node(function.clone()),
            |parent| self.base.node(parent),
        );
        let mut edits = Vec::from_iter(edit);
        let place = self.base.place(whole);
        edits.push(Edit::Replace {
            location: place,
            replacement: written.clone(),
        });
        let message =
            format!("`{name}` is not an operation of `{owner}`, but a function{of_module}");
        let report = Report::new(SpecRule::EXP_40, place, message);
        self.base.diagnostics.error(report.hint(Hint {
            message: format!("write {import}`{written}(...)`"),
            edits,
        }))
    }

    /// The error for `Notes.at` and the other short forms of `deriving (Remote)` when the module of
    /// the effect has no function `fn api() -> Api`, without which they are not written (PRG-20).
    fn short_form_without_api(
        &mut self,
        effect: ItemId,
        function: &SyntaxToken,
    ) -> Option<ErrorReported> {
        let program = self.base.names.program;
        let owner = program.text(effect.name);
        let through = program.symbols.intern(&format!("{owner}.through"));
        let derived = (program.trees)(effect.file).named(through)?;
        if derived.written_for != Some(effect) || !short::is_short_form(function.text()) {
            return None;
        }
        let node = self.base.node(function.clone());
        let message = format!(
            "`deriving (Remote)` writes `{owner}.{}` only next to a function `api() -> Api`, which \
             says where the service answers; declare it in the module of `{owner}`",
            function.text()
        );
        Some(self.base.error(SpecRule::PRG_20, node, message))
    }

    /// `Notes.through`, which `deriving (Remote)` wrote for the effect (PRG-20).
    fn written_for(&mut self, effect: ItemId, function: &SyntaxToken) -> Option<Expr> {
        let program = self.base.names.program;
        let name = format!("{}.{}", program.text(effect.name), function.text());
        let tree = (program.trees)(effect.file);
        let item = tree.named(program.symbols.intern(&name))?;
        if item.written_for != Some(effect) {
            return None;
        }
        if !item.visible_to(self.base.item.file, program.modules) {
            let place = self.base.place(self.base.node(function.clone()));
            let report = names::private(item, &name, place);
            return Some(Expr::Error(self.base.diagnostics.error(report)));
        }
        Some(Expr::Function(item.id))
    }
}
