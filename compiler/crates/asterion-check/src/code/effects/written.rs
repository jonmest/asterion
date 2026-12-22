//! The effects that are written in the code, or left out.

use std::mem;

use asterion_diag::Diagnostics;
use asterion_resolve::Row;
use asterion_span::NodeId;

use crate::checker::Checker;
use crate::program::start;
use crate::types::ty::TyId;
use crate::types::unify::{Origin, VariableKind};

impl Checker<'_, '_> {
    /// The effects in the signature of this declaration. They are found out if nobody wrote them
    /// (CMD-04).
    pub(crate) fn own_row(&mut self, row: &Row) -> TyId {
        let modules = self.context.program().modules;
        if modules.leaves_out_effects(self.item.file)
            && start::main_function(&self.context) == Some(self.item)
        {
            let kind = VariableKind::Row;
            return self.unifier.variable(kind, Origin::Effects, NodeId::ROOT);
        }
        let mut hidden = Diagnostics::default();
        let types = &self.signature.types;
        let before = self.found.named.len();
        let row = self.in_written(types, &mut hidden, |written, source| {
            written.row(row, source, NodeId::ROOT)
        });
        self.found.named.truncate(before);
        self.simplify(row, NodeId::ROOT)
    }

    /// Effects that are written in the code.
    pub(crate) fn written_row(&mut self, row: &Row, node: NodeId) -> TyId {
        let mut diagnostics = mem::take(&mut self.diagnostics);
        let types = &self.body.types;
        let row = self.in_written(types, &mut diagnostics, |written, source| {
            written.row(row, source, node)
        });
        self.diagnostics = diagnostics;
        self.simplify(row, node)
    }
}
