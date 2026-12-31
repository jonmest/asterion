//! What resolving signatures and resolving code have in common.

use std::mem;
use std::sync::Arc;

use asterion_diag::{Diagnostics, ErrorReported, Location, Report, ice};
use asterion_span::{Arena, FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxElement, SyntaxNode, SyntaxToken};

use crate::code::tree::Located;
use crate::derive::remote::{self, Origin};
use crate::modules::elsewhere::Missing;
use crate::modules::item_tree::{Item, Visibility};
use crate::modules::module_scope::ModuleScope;
use crate::modules::names::{Definition, Names, Primitive};
use crate::modules::other_names::Parts;
use crate::modules::passed_on::Given;
use crate::modules::suggest::Listing;
use crate::modules::{names, other_names, suggest};
use crate::signature::Binding;
use crate::source_map::{Declaration, Numbers, Parent, Read};
use crate::types::{ParamId, TypeId, TypeRef};

/// Whether `node` has `kind` as a token. Then the parser reported what is wrong after it.
pub(crate) fn has_token(node: &SyntaxNode, kind: asterion_syntax::SyntaxKind) -> bool {
    asterion_syntax::child_tokens(node).any(|token| token.kind() == kind)
}

/// The type that has a trait.
pub(crate) const SELF_TYPE: &str = "Self";

/// The state while one declaration is resolved.
pub(crate) struct Lowering<'program> {
    pub(crate) names: Names<'program>,
    pub(crate) item: ItemId,
    pub(crate) numbers: Numbers,
    /// The type parameters in scope. In a trait, the first one is `Self`.
    pub(crate) type_params: Vec<Symbol>,
    /// How many of them belong to the trait or implementation around the declaration.
    pub(crate) outer_params: usize,
    /// What `Self` stands for in an implementation.
    pub(crate) self_type: Option<TypeId>,
    /// The implementation of a trait around the declaration, or the declaration itself if it is one.
    pub(crate) implementation: Option<ItemId>,
    /// The types that the implementation has chosen so far (TYP-34).
    pub(crate) own_types: Vec<Binding>,
    /// The names of all types that the implementation chooses.
    pub(crate) own_names: Vec<Symbol>,
    pub(crate) types: Arena<Located<TypeRef>>,
    /// Who can see the types that are resolved right now (MOD-12).
    pub(crate) audience: Visibility,
    pub(crate) diagnostics: Diagnostics,
    /// Proof that the file has syntax errors, if it does. Only then can parts of the tree be
    /// missing.
    syntax_error: Option<ErrorReported>,
    /// Where the declaration comes from, if `deriving (Remote)` wrote it (PRG-20).
    pub(crate) origin: Option<Arc<Origin>>,
}

impl<'program> Lowering<'program> {
    pub(crate) fn new(
        names: &Names<'program>,
        declaration: &Declaration,
        syntax_error: Option<ErrorReported>,
        read: Read,
    ) -> Self {
        let mut lowering = Self {
            names: *names,
            item: declaration.id,
            numbers: declaration.numbers(read),
            type_params: Vec::new(),
            outer_params: 0,
            self_type: None,
            implementation: None,
            own_types: Vec::new(),
            own_names: Vec::new(),
            types: Arena::default(),
            audience: Visibility::Private,
            diagnostics: Diagnostics::default(),
            syntax_error,
            origin: declaration.origin.clone(),
        };
        let is_trait = matches!(declaration.syntax, ast::Item::Trait(_));
        if matches!(declaration.parent, Parent::Trait(..)) || is_trait {
            lowering
                .type_params
                .push(names.program.symbols.intern(SELF_TYPE));
        }
        lowering.add_type_params(declaration.outer_generics().as_ref());
        // The type parameters of the function have no meaning in the type of the implementation.
        if let Parent::Impl(implementation, parent) = &declaration.parent {
            lowering.implementation = parent.trait_name().map(|_| *implementation);
            let target = parent.target();
            let ty = lowering.reported_elsewhere(|lowering| {
                lowering.optional_type(target.as_ref(), NodeId::ROOT)
            });
            lowering.self_type = Some(ty);
            lowering
                .reported_elsewhere(|lowering| lowering.chosen_types(parent.members().as_ref()));
        }
        lowering.outer_params = lowering.type_params.len();
        lowering.add_type_params(declaration.syntax.generics().as_ref());
        lowering
    }

    pub(crate) fn add_type_params(&mut self, generics: Option<&ast::GenericParams>) {
        let params = generics.into_iter().flat_map(ast::GenericParams::params);
        let names = params.filter_map(|param| param.name());
        let symbols = self.names.program.symbols;
        self.type_params
            .extend(names.map(|name| symbols.intern(name.text())));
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
        self.unknown_with(token, what, more, None)
    }

    /// Reports the name of `type Alias = Name` that does not exist. The writer may have meant a
    /// type with one variant, which is written with a `|` (GRM-05).
    pub(crate) fn unknown_alias_target(
        &mut self,
        alias: &SyntaxToken,
        token: &SyntaxToken,
    ) -> ErrorReported {
        let note = format!(
            "without a `|`, `{alias}` is another name for a type, and there is no type `{token}`; \
             a type with one variant is written `type {alias} = | {token}`"
        );
        self.unknown_with(token, "type", &[], Some(note))
    }

    fn unknown_with(
        &mut self,
        token: &SyntaxToken,
        what: &str,
        more: &[Symbol],
        note: Option<String>,
    ) -> ErrorReported {
        if asterion_syntax::is_keyword(token.text()) {
            let place_node = self.node(token.clone());
            return self.missing(place_node);
        }
        let text = token.text();
        let place = self.place(self.node(token.clone()));
        let message = format!("there is no {what} called `{text}` here");
        let report = Report::new(SpecRule::MOD_24, place, message);
        if let Some(note) = suggest::in_its_own_let(token) {
            return self.diagnostics.error(report.note(note));
        }
        if let Some(report) = self.told_apart(token, &report) {
            return self.diagnostics.error(report);
        }
        let is_upper = |name: &str| name.starts_with(|first: char| first.is_ascii_uppercase());
        let own = self.names.own.names().iter();
        let prelude = self.names.prelude.into_iter().flat_map(ModuleScope::names);
        // The modules that the prelude imports cannot be used here.
        let prelude = prelude.filter(|name| self.names.find(**name).is_some());
        let names = own.chain(prelude).chain(&self.type_params).chain(more);
        let primitives = Primitive::ALL.map(|primitive| primitive.name().to_owned());
        let candidates = names
            .map(|name| self.text(*name))
            .chain(primitives)
            .chain(["Array".to_owned()])
            .filter(|name| is_upper(name) == is_upper(text));
        let report = suggest::did_you_mean(report, text, candidates);
        let report = match note {
            Some(note) => report.note(note),
            None => report,
        };
        self.diagnostics.error(report)
    }

    /// The report about a name that is not there, but that something else has: another language, a
    /// module that is not imported, or a declaration with another name (MOD-32).
    fn told_apart(&self, token: &SyntaxToken, report: &Report) -> Option<Report> {
        let text = token.text();
        let foreign = suggest::foreign(text);
        let is_called = after(token) == After::Arguments;
        let is_upper = text.starts_with(|first: char| first.is_ascii_uppercase());
        let missing = Missing::used(self.names.program, self.item.file, self.symbol(token));
        // A type is no variant, and a function can be an operation.
        let parts = if is_upper {
            Parts::LeftOut
        } else {
            Parts::Included
        };
        if (is_called || is_upper)
            && let Some(advice) = missing.other_name_of_known(parts)
        {
            return Some(advice.on(report.clone()));
        }
        if (foreign.is_none() || !is_called)
            && let Some(report) = self.not_imported(token, report.location())
        {
            return Some(report);
        }
        if foreign.is_some() {
            return Some(suggest::with_foreign(report.clone(), text));
        }
        Some(missing.other_name()?.on(report.clone()))
    }

    /// The report about a type, effect, or trait that another module declares for others, or about
    /// a module before a dot, if this module only has to import it. The words are the same
    /// wherever the name stands in the file, and it is reported once.
    fn not_imported(&self, token: &SyntaxToken, place: Location) -> Option<Report> {
        not_imported(
            &self.names,
            self.item.file,
            self.symbol(token),
            after(token),
            place,
        )
    }

    /// Adds what may have been meant by a name that the module `file` does not have: one of its own
    /// names, or something in another module. `more` are other names that are possible there.
    fn with_other_item(
        &self,
        report: Report,
        file: FileId,
        token: &SyntaxToken,
        more: &[Symbol],
    ) -> Report {
        let (program, from, written) = (self.names.program, self.item.file, token.text());
        let missing = Missing::used(program, from, self.symbol(token));
        if let Some(called) = other_names::called_in(file, written, &program, from) {
            return called.on(report);
        }
        let whole = token.parent().filter(|parent| {
            let after = parent.text_range().end();
            token.text_range().end() == after && parent.text().contains_char('.')
        });
        let whole = whole.map(|whole| self.place(self.node(whole)));
        let known = missing.operation_of(file, &self.names, whole);
        let known = known.or_else(|| missing.function_of_a_part(file));
        if let Some(advice) = known.or_else(|| missing.function_of_a_trait(file)) {
            return advice.on(report);
        }
        let mut names = other_names::names_of(file, &program, from);
        names.extend(more.iter().map(|name| self.text(*name)));
        let close = suggest::nearest(report.clone(), written, &names, Listing::Close);
        if close != report {
            return close;
        }
        if let Some(advice) = missing.advice_in(file).filter(|_| more.is_empty()) {
            return advice.on(report);
        }
        // What another module has is no operation of this effect, and neither is a function beside it.
        if !more.is_empty() {
            names = more.iter().map(|name| self.text(*name)).collect();
        }
        let report = suggest::nearest(report, written, &names, Listing::Few);
        match program.modules.path_of(file) {
            Some(path) if !more.is_empty() && program.modules.is_in_library(file) => report.note(
                format!("`asterion doc {path}` shows the functions beside its operations"),
            ),
            _ => report,
        }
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
        let program = self.names.program;
        let modules = program.modules;
        let place = self.place(self.node(token.clone()));
        let is_known = |given: &Given<'_>| !program.is_internal(given.item, self.item.file);
        let given = program.given(file, self.symbol(token)).filter(is_known);
        let Some(given) = given else {
            let report = Report::new(SpecRule::MOD_24, place, missing);
            let report = self.with_other_item(report, file, token, more);
            return Err(self.diagnostics.error(report));
        };
        let item = given.item;
        if !given.is_for(self.item.file, modules) {
            let report = if given.visibility == Visibility::Private {
                names::private(item, token.text(), place)
            } else {
                names::other_package(item, token.text(), place)
            };
            return Err(self.diagnostics.error(report));
        }
        // What `deriving (Remote)` wrote is for the service too, and a page does not call that.
        if self.origin.is_none()
            && let Some(denial) = modules.effect_without_target(self.item.file, file, token.text())
        {
            return Err(self.diagnostics.error(denial.report(place)));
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
        let missing = format!(
            "the module `{}` has nothing called `{}`",
            module.text(),
            name.text()
        );
        self.item_of_module(file, name, &missing, &[])
    }

    /// What the name `token` stands for, apart from local variables and type parameters. In the
    /// code that `deriving (Remote)` wrote, `remote`, `http`, and `async` are the modules of the
    /// library, except in what it copied from the effect (PRG-20).
    pub(crate) fn find(&self, token: &SyntaxToken) -> Option<Definition> {
        if let Some(origin) = &self.origin
            && !origin.is_copied(token.text_range())
            && let Some(module) = remote::library_module(token.text())
            && let Some(file) = self.names.program.modules.find(module)
        {
            return Some(Definition::Module(file));
        }
        self.names.find(self.symbol(token))
    }

    /// Whether `token` is in a part of the effect that `deriving (Remote)` copied, which the effect
    /// itself resolves and reports (PRG-20).
    pub(crate) fn is_copied(&self, token: &SyntaxToken) -> bool {
        let origin = self.origin.as_ref();
        origin.is_some_and(|origin| origin.is_copied(token.text_range()))
    }

    /// Finds the module that `token` stands for.
    pub(crate) fn module(&mut self, token: &SyntaxToken) -> Result<FileId, ErrorReported> {
        match self.find(token) {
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
                self.diagnostics
                    .error(report.label(first, "the first one is here"));
            } else {
                seen.push(token);
            }
        }
    }
}

/// What stands after the name `token`.
fn after(token: &SyntaxToken) -> After {
    match token.next_token() {
        Some(next) if next.text() == "." => After::Dot,
        Some(next) if next.text() == "(" => After::Arguments,
        // A function in front of a text, as in `sql"select 1"`.
        Some(next) if next.text().starts_with('"') => After::Arguments,
        _ if is_piped(token) => After::Arguments,
        _ => After::Other,
    }
}

/// Whether `name` is the function in `x |> name`, which needs no parentheses (EXP-10).
fn is_piped(name: &SyntaxToken) -> bool {
    let node = name.parent();
    let pipe = node.as_ref().and_then(SyntaxNode::parent);
    pipe.and_then(ast::PipeExpr::cast)
        .and_then(|pipe| pipe.function())
        .is_some_and(|function| Some(function.syntax()) == node.as_ref())
}

/// What stands after a name that is not known.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    /// A dot, so that the name can be that of a module.
    Dot,
    /// A `(` or a text, or a `|>` before it, so that the name is that of a function or a variant.
    Arguments,
    Other,
}

/// The report about `name`, if modules that can be imported into the file `from` have something
/// with this name, or are called so and it stands before a dot. A name in lower case that is not
/// called is most likely a variable, so nothing is said about functions with this name.
// [MOD-31]
pub(crate) fn not_imported(
    names: &Names<'_>,
    from: FileId,
    name: Symbol,
    after: After,
    place: Location,
) -> Option<Report> {
    let text = names.program.text(name);
    let missing = Missing {
        called: (after == After::Arguments).then_some(place),
        ..Missing::used(names.program, from, name)
    };
    let is_upper = text.starts_with(|first: char| first.is_ascii_uppercase());
    let advice = match after {
        After::Dot if !is_upper => missing.as_module()?,
        After::Other if !is_upper => return None,
        After::Dot | After::Arguments | After::Other => missing.advice()?,
    };
    let message = if is_upper || after == After::Dot {
        format!("`{text}` is not imported here")
    } else {
        format!("there is no function called `{text}` here")
    };
    let report = advice.on(Report::new(SpecRule::MOD_24, place, message).once());
    // `console.log` is written differently, and not a missing import.
    Some(suggest::with_foreign(report, &text))
}
