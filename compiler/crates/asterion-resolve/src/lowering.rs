//! What resolving signatures and resolving code have in common.

use std::mem;

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_span::{Arena, FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::{SyntaxElement, SyntaxToken};

use crate::code::tree::Located;
use crate::modules::item_tree::{Item, Visibility};
use crate::modules::module_scope::ModuleScope;
use crate::modules::names::{Definition, Names, Primitive};
use crate::modules::{module_scope, suggest};
use crate::source_map::{Declaration, Numbers, Parent};
use crate::types::{ParamId, TypeId, TypeRef};

/// The type that has a trait.
pub(crate) const SELF_TYPE: &str = "Self";

/// The state while one declaration is resolved.
pub(crate) struct Lowering<'program> {
    pub(crate) names: Names<'program>,
    pub(crate) item: ItemId,
    pub(crate) numbers: Numbers,
    /// The type parameters in scope. In a trait, the first one is `Self`.
    pub(crate) type_params: Vec<Symbol>,
    /// What `Self` stands for in an implementation.
    pub(crate) self_type: Option<TypeId>,
    pub(crate) types: Arena<Located<TypeRef>>,
    /// Who can see the types that are resolved right now (MOD-12).
    pub(crate) audience: Visibility,
    pub(crate) diagnostics: Diagnostics,
    /// Proof that the file has syntax errors, if it does. Only then can parts of the tree be
    /// missing.
    syntax_error: Option<ErrorReported>,
}

impl<'program> Lowering<'program> {
    pub(crate) fn new(
        names: &Names<'program>,
        declaration: &Declaration,
        syntax_error: Option<ErrorReported>,
    ) -> Self {
        let outer = declaration.outer_generics();
        let own = declaration.syntax.generics();
        let lists = outer.into_iter().chain(own);
        let params = lists.flat_map(|list| list.params());
        let symbols = names.program.symbols;
        let names_of_params = params.filter_map(|param| param.name());
        let names_of_params = names_of_params.map(|name| symbols.intern(name.text()));
        let is_in_trait = matches!(declaration.parent, Parent::Trait(..));
        let self_param = is_in_trait.then(|| symbols.intern(SELF_TYPE));
        let mut lowering = Self {
            names: *names,
            item: declaration.id,
            numbers: declaration.numbers(),
            type_params: self_param.into_iter().chain(names_of_params).collect(),
            self_type: None,
            types: Arena::default(),
            audience: Visibility::Private,
            diagnostics: Diagnostics::default(),
            syntax_error,
        };
        if let Parent::Impl(_, parent) = &declaration.parent {
            let target = parent.target();
            let ty = lowering.reported_elsewhere(|lowering| {
                lowering.optional_type(target.as_ref(), NodeId::ROOT)
            });
            lowering.self_type = Some(ty);
        }
        lowering
    }

    /// Resolves a part of the implementation around a function, which reports its own problems.
    pub(crate) fn reported_elsewhere<T>(&mut self, lower: impl FnOnce(&mut Self) -> T) -> T {
        let own = mem::take(&mut self.diagnostics);
        let result = lower(self);
        self.diagnostics = own;
        result
    }

    pub(crate) fn node(&self, element: impl Into<SyntaxElement>) -> NodeId {
        self.numbers.of(element)
    }

    pub(crate) fn symbol(&self, token: &SyntaxToken) -> Symbol {
        self.names.program.symbols.intern(token.text())
    }

    pub(crate) fn text(&self, symbol: Symbol) -> String {
        self.names.program.text(symbol)
    }

    pub(crate) fn place(&self, node: NodeId) -> Location {
        Location::node(self.item, node)
    }

    pub(crate) fn error(
        &mut self,
        rule: SpecRule,
        node: NodeId,
        message: impl Into<String>,
    ) -> ErrorReported {
        let report = Report::new(rule, self.place(node), message);
        self.diagnostics.error(report)
    }

    /// Something is missing in the code, which the parser has reported.
    pub(crate) fn missing(&mut self, node: NodeId) -> ErrorReported {
        self.syntax_error.unwrap_or_else(|| {
            let place = self.place(node);
            ice!(
                self.diagnostics,
                place,
                "the syntax tree is incomplete here, but the parser reported nothing"
            )
        })
    }

    pub(crate) fn has_syntax_error(&self) -> bool {
        self.syntax_error.is_some()
    }

    pub(crate) fn has_errors(&self) -> bool {
        self.diagnostics.has_errors()
    }

    pub(crate) fn type_param(&self, name: Symbol) -> Option<ParamId> {
        let mut params = self.type_params.iter();
        params.position(|param| *param == name).map(ParamId::new)
    }

    /// Reports a name that does not exist.
    pub(crate) fn unknown(
        &mut self,
        token: &SyntaxToken,
        what: &str,
        more: &[Symbol],
    ) -> ErrorReported {
        let text = token.text();
        let place = self.place(self.node(token.clone()));
        let message = format!("there is no {what} called `{text}` here");
        let own = self.names.own.names().iter();
        let prelude = self.names.prelude.into_iter().flat_map(ModuleScope::names);
        // The modules that the prelude imports cannot be used here.
        let prelude = prelude.filter(|name| self.names.find(**name).is_some());
        let names = own.chain(prelude).chain(&self.type_params).chain(more);
        let is_upper = |name: &str| name.starts_with(|first: char| first.is_ascii_uppercase());
        let primitives = Primitive::ALL.map(|primitive| primitive.name().to_owned());
        let candidates = names
            .map(|name| self.text(*name))
            .chain(primitives)
            .filter(|name| is_upper(name) == is_upper(text));
        let report = suggest::did_you_mean(
            Report::new(SpecRule::MOD_24, place, message),
            text,
            candidates,
        );
        self.diagnostics.error(report)
    }

    /// Finds the declaration `token` in another module, or in this one. `missing` says what is wrong
    /// if it is not there, and `more` are names that may have been meant.
    pub(crate) fn item_of_module(
        &mut self,
        file: FileId,
        token: &SyntaxToken,
        missing: &str,
        more: &[Symbol],
    ) -> Result<&'program Item, ErrorReported> {
        let tree = (self.names.program.trees)(file);
        let place = self.place(self.node(token.clone()));
        let Some(item) = tree.named(self.symbol(token)) else {
            let visible = tree
                .items
                .iter()
                .filter(|item| item.visible_to(self.item.file));
            let names = visible.map(|item| &item.id.name).chain(more);
            let names = names.map(|name| self.text(*name));
            let report = Report::new(SpecRule::MOD_24, place, missing);
            let report = suggest::did_you_mean(report, token.text(), names);
            return Err(self.diagnostics.error(report));
        };
        if !item.visible_to(self.item.file) {
            let report = module_scope::private(item, token.text(), place);
            return Err(self.diagnostics.error(report));
        }
        Ok(item)
    }

    /// Finds the declaration `name` in the module that `module` stands for.
    pub(crate) fn item_of(
        &mut self,
        module: &SyntaxToken,
        name: &SyntaxToken,
    ) -> Result<&'program Item, ErrorReported> {
        let file = self.module(module)?;
        let missing = format!("`{}` does not declare `{}`", module.text(), name.text());
        self.item_of_module(file, name, &missing, &[])
    }

    /// Finds the module that `token` stands for.
    pub(crate) fn module(&mut self, token: &SyntaxToken) -> Result<FileId, ErrorReported> {
        match self.names.find(self.symbol(token)) {
            Some(Definition::Module(file)) => Ok(file),
            Some(Definition::Error(error)) => Err(error),
            _ => Err(self.unknown(token, "module", &[])),
        }
    }

    /// Reports names that occur more than once in a list.
    pub(crate) fn check_unique(
        &mut self,
        what: &str,
        tokens: impl IntoIterator<Item = SyntaxToken>,
    ) {
        let mut seen: Vec<SyntaxToken> = Vec::new();
        for token in tokens {
            if let Some(first) = seen.iter().find(|other| other.text() == token.text()) {
                let message = format!("there are two {what} called `{}`", token.text());
                let report = Report::new(
                    SpecRule::MOD_29,
                    self.place(self.node(token.clone())),
                    message,
                );
                let first = self.place(self.node(first.clone()));
                self.diagnostics.error(report.label(first, "the first one"));
            } else {
                seen.push(token);
            }
        }
    }
}
