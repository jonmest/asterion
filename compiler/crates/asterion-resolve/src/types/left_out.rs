//! Types that a declaration leaves out: of the result of `main` (PRG-78), of a `let` with a literal
//! (TYP-16), and those that have to be written.

use asterion_diag::{Edge, Edit, Fix, Report};
use asterion_span::NodeId;
use asterion_spec::SpecRule;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::lowering::{self, Lowering};
use crate::modules::item_tree::Visibility;
use crate::modules::names::Primitive;
use crate::source_map::Parent;
use crate::types::{self, TypeId, TypeRef};

/// The function that a program starts with (PRG-01).
pub const MAIN: &str = "main";

/// What helps when a public `main` says too little: nothing calls `main`, so it is not public.
pub const PUBLIC_MAIN: &str = "without `pub`, `main` can leave out its result and its effects";

impl Lowering<'_> {
    /// The type after `->`. Without one, the person is told what to write.
    pub(crate) fn result_type(&mut self, function: &ast::Fn, parent: &Parent) -> TypeId {
        if function.return_type().is_some()
            || lowering::has_token(function.syntax(), SyntaxKind::Arrow)
        {
            return self.optional_type(function.return_type().as_ref(), NodeId::ROOT);
        }
        if self.is_main(function, parent) {
            return self.add_type(TypeRef::Primitive(Primitive::Unit), NodeId::ROOT);
        }
        let shown = types::of_result(function);
        let message = match &shown {
            Some(ty) => format!(
                "a function needs the type of its result: write `-> {ty}` after the parameters"
            ),
            None => "a function needs the type of its result, as in `-> Unit`".to_owned(),
        };
        let at = function.params().map(|params| params.syntax().clone());
        let node = at.map_or(NodeId::ROOT, |at| self.node(at));
        let mut report = Report::new(SpecRule::TYP_16, self.place(node), message);
        if let Some(ty) = shown {
            report = report.fix(self.type_to_write(node, format!(" -> {ty}")));
        }
        if self.is_called_main(function, parent) {
            report = report.note(PUBLIC_MAIN);
        }
        let error = self.diagnostics.error(report);
        self.add_type(TypeRef::Error(error), NodeId::ROOT)
    }

    /// Writes a type after the code at `node`, such as ` -> Unit` after parameters.
    fn type_to_write(&self, node: NodeId, text: String) -> Fix {
        let title = format!("write `{}`", text.trim_start_matches([' ', ':']));
        let edit = Edit::Insert {
            location: self.place(node),
            side: Edge::After,
            text,
        };
        Fix::new(title, edit)
    }

    /// The type of a top-level `let`. Without one, the person is told what to write.
    pub(crate) fn constant_type(&mut self, item: &ast::Const) -> TypeId {
        if item.annotation().is_some() || lowering::has_token(item.syntax(), SyntaxKind::Colon) {
            return self.optional_type(item.annotation().as_ref(), NodeId::ROOT);
        }
        let name = item.name();
        let written = name.as_ref().map_or("limit", |name| name.text());
        let value = item.value();
        let needs = match types::of_constant(value.as_ref()) {
            Ok(primitive) => return self.add_type(TypeRef::Primitive(primitive), NodeId::ROOT),
            Err(needs) => needs,
        };
        let message = needs.message(written);
        let node = name.map_or(NodeId::ROOT, |name| self.node(name));
        let mut report = Report::new(SpecRule::TYP_16, self.place(node), message);
        for ty in needs.types() {
            report = report.fix(self.type_to_write(node, format!(": {ty}")));
        }
        let error = self.diagnostics.error(report);
        self.add_type(TypeRef::Error(error), NodeId::ROOT)
    }

    /// Whether the code of a function says which effects it has. A public `main` without a result
    /// has a message already, and gets none about its effects.
    pub(crate) fn finds_effects(&self, function: &ast::Fn, parent: &Parent) -> bool {
        let has_result = function.return_type().is_some();
        function.effects().is_none()
            && (self.is_main(function, parent)
                || !has_result && self.is_called_main(function, parent))
    }

    /// Whether a function is a `main` that may leave out its result and its effects (PRG-78). A
    /// public one says what it does, as every public function.
    pub(crate) fn is_main(&self, function: &ast::Fn, parent: &Parent) -> bool {
        self.audience == Visibility::Private && self.is_called_main(function, parent)
    }

    fn is_called_main(&self, function: &ast::Fn, parent: &Parent) -> bool {
        *parent == Parent::File
            && self.text(self.item.name) == MAIN
            && function.name().is_some_and(|name| name.text() == MAIN)
    }
}
