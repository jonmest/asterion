//! Calls of trait functions, such as `shape.area()`, `Shape.area(shape)`, `T.unit()`, and
//! `Square.unit()`.

use asterion_diag::{Edit, ErrorReported, Hint, Report};
use asterion_resolve::{
    Author, CalledOn, Definition, ExprId, Member, OfType, ParamId, Signature, TraitElsewhere,
};
use asterion_span::{ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::ClauseTypes;
use crate::checker::Checker;
use crate::code::calls::Callable;
use crate::context::Context;
use crate::traits::functions;
use crate::traits::search;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

/// The rule that says which function is called.
pub(crate) fn rule_of(called: CalledOn) -> SpecRule {
    match called {
        CalledOn::Value => SpecRule::EXP_39,
        CalledOn::Type => SpecRule::EXP_40,
    }
}

/// The function of a trait with this name.
fn member(of: ItemId, name: Symbol, context: &Context<'_>) -> Option<Member> {
    let mut members = context.declared_trait(of)?.members.iter();
    members.find(|member| member.name == name).copied()
}

impl Checker<'_, '_> {
    /// Finds a function that the traits of a type offer. Returns `None` if there is none.
    // [EXP-39]
    pub(crate) fn trait_function(
        &mut self,
        ty: TyId,
        name: Symbol,
        form: CalledOn,
        node: NodeId,
    ) -> Option<Result<ItemId, TyId>> {
        let mut found = Vec::new();
        for of in self.traits_with(name, form) {
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            match search.is_possible(ty, of) {
                Ok(true) => found.push(of),
                Ok(false) => {}
                Err(_) => {
                    let place = self.place(node);
                    let report = Report::new(SpecRule::ARC_20, place, search::TOO_LARGE);
                    let error = self.report(report);
                    return Some(Err(self.poison(error)));
                }
            }
        }
        // What the module has itself comes before a trait of the prelude with the same name.
        if found.iter().any(|of| !self.context.is_hidden(*of)) {
            found.retain(|of| !self.context.is_hidden(*of));
        }
        let first = member(*found.first()?, name, &self.context)?;
        if found.len() == 1 {
            return Some(Ok(first.item));
        }
        // With the mistake fixed, only one of them may fit.
        if let Some(error) = self.unifier.error_in(ty) {
            return Some(Err(self.poison(error)));
        }
        let text = self.text(name);
        // [MOD-32] The function that is meant has another name here, so none of the traits is.
        let own = self.other_names(ty, &text);
        if let Some(own) = asterion_resolve::called(&text, &own) {
            let message = format!("`{}` has no function `{text}`", self.writer().text(ty));
            let report = Report::new(rule_of(form), self.place(node), message);
            let error = self.report(report.note(own));
            return Some(Err(self.poison(error)));
        }
        let traits: Vec<_> = found
            .iter()
            .map(|of| format!("`{}`", self.text(of.name)))
            .collect();
        let calls: Vec<_> = found
            .iter()
            .filter_map(|of| member(*of, name, &self.context))
            .map(|member| {
                let call = self.text(member.item.name);
                match form {
                    CalledOn::Value => format!("`{call}(value)`"),
                    CalledOn::Type => format!("`{call}`"),
                }
            })
            .collect();
        let message = format!(
            "several traits have a function `{text}` for this type: {}",
            traits.join(", ")
        );
        let report = Report::new(rule_of(form), self.place(node), message);
        let advice = format!(
            "write the trait before the function, as in {}",
            calls.join(" or ")
        );
        let error = self.report(report.note(advice));
        Some(Err(self.poison(error)))
    }

    /// The traits that code in this file can name and that have a function like this.
    pub(crate) fn traits_with(&self, name: Symbol, form: CalledOn) -> Vec<ItemId> {
        let traits = self.context.implementations.with_function(name).iter();
        let usable = traits.filter(|of| {
            let named = self.body.author == Author::Deriving
                || self.context.names.can_name_trait(**of, self.item.file);
            let has_self = || {
                let member = member(**of, name, &self.context);
                member.is_some_and(|member| functions::takes_self(member.item, &self.context))
            };
            named && self.can_call(**of, name) && (form == CalledOn::Type || has_self())
        });
        usable.copied().collect()
    }

    /// Whether this code can name a function of a trait. What the compiler writes can call each.
    fn can_call(&self, of: ItemId, name: Symbol) -> bool {
        let is_for_others = self.body.author == Author::Deriving;
        is_for_others
            || !self
                .context
                .is_only_for_the_library(of, name, self.item.file)
    }

    /// The error of an import that would have brought a trait with the function `name`, so that the
    /// missing function is not a mistake of its own.
    // [MOD-31]
    pub(crate) fn trait_of_failed_import(&self, name: Symbol) -> Option<ErrorReported> {
        let own = self.context.names.own;
        let program = self.context.program();
        let failed = |name: Symbol| match own.find(name) {
            Some(Definition::Error(error)) => Some(error),
            _ => None,
        };
        let mut traits = self.context.implementations.with_function(name).iter();
        traits.find_map(|of| {
            failed(of.name).or_else(|| {
                let path = program.modules.path_to(*of)?;
                failed(program.symbols.intern(path.rsplit('/').next()?))
            })
        })
    }

    /// A visible trait with this function that this file cannot name, and can import.
    ///
    /// Prefers one that the type can implement.
    fn trait_not_named(&mut self, ty: TyId, name: Symbol, form: CalledOn) -> Option<ItemId> {
        let context = self.context;
        let modules = context.program().modules;
        let from = self.item.file;
        let importable: Vec<String> = modules.importable_from(from).collect();
        let has_self = |of: ItemId| {
            member(of, name, &context)
                .is_some_and(|member| functions::takes_self(member.item, &context))
        };
        let traits = context.implementations.with_function(name).iter();
        let traits = traits.filter(|of| {
            let importable_here = modules
                .path_to(**of)
                .is_some_and(|path| importable.contains(&path));
            let visible = context
                .program()
                .item(**of)
                .is_some_and(|item| item.visible_to(from, modules));
            let named = context.names.can_name_trait(**of, from);
            let hidden = context.is_hidden(**of);
            importable_here
                && visible
                && !named
                && !hidden
                && (form == CalledOn::Type || has_self(**of))
        });
        let traits: Vec<ItemId> = traits.copied().collect();
        let mut fallback = None;
        for of in traits {
            fallback.get_or_insert(of);
            let mut search = Search::new(self.context, self.signature, &mut self.unifier);
            if matches!(search.is_possible(ty, of), Ok(true)) {
                return Some(of);
            }
        }
        fallback
    }

    /// Adds what could help if a type does not have the function `name`.
    pub(crate) fn with_advice_about_traits(
        &mut self,
        report: Report,
        ty: TyId,
        name: Symbol,
        form: CalledOn,
    ) -> Report {
        let Some(of) = self.traits_with(name, form).first().copied() else {
            if let Some(of) = self.trait_not_named(ty, name, form) {
                return self.with_advice_about_not_named(report, ty, of);
            }
            let program = self.context.program();
            let elsewhere = asterion_resolve::trait_elsewhere(program, self.item.file, name, form);
            if let Some(TraitElsewhere { module, name }) = elsewhere {
                return report.hint(self.import_of_trait(module, name));
            }
            let others = self.traits_with(name, CalledOn::Type);
            let own = others.iter().find(|of| {
                let mut search = Search::new(self.context, self.signature, &mut self.unifier);
                matches!(search.is_possible(ty, **of), Ok(true))
            });
            return match own.or(others.first()) {
                Some(of) => report.note(format!(
                    "the function `{}` has no `self`, so call it on the type and not on a value",
                    self.text(of.name) + "." + &self.text(name)
                )),
                None => report,
            };
        };
        let of_name = self.text(of.name);
        let label = format!("`{of_name}` has this function");
        let report = report.label(self.context.name_of(of), label);
        if let Ty::Param(parameter) = *self.unifier.get(ty) {
            let report = report.note(self.how_to_ask_for(parameter, &[of]));
            self.with_bounds_to_add(report, parameter, &[of])
        } else {
            self.with_implementation(report, ty, of)
        }
    }

    /// Says which trait a module that is not imported has, and the import line to write, together with the
    /// implementation if the type has none. The report stays as it was if this package cannot write that one.
    fn with_advice_about_not_named(&mut self, report: Report, ty: TyId, of: ItemId) -> Report {
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let has_it = matches!(search.is_possible(ty, of), Ok(true));
        let is_open = self.owner_of_type(ty).is_none();
        let missing = self.implementation_to_write(ty, of).filter(|_| !has_it);
        if !has_it && !is_open && missing.is_none() {
            return report;
        }
        let trait_name = self.text(of.name);
        let program = self.context.program();
        let modules = program.modules;
        let module = program.import_path(of, self.item.file).unwrap_or_default();
        // Nobody has to read the standard library to call its functions.
        let report = if modules.is_in_library(of.file) {
            report
        } else {
            let label = format!("`{trait_name}` has this function");
            report.label(self.context.name_of(of), label)
        };
        let mut hint = self.import_of_trait(module.clone(), trait_name.clone());
        if let Some(written) = missing {
            hint.message = format!(
                "the trait `{trait_name}` of `{module}` has this function, and `{}` does not implement \
                 it: write `import {module} ({trait_name})` and {written}",
                self.writer().text(ty)
            );
        }
        report.hint(hint)
    }

    /// The import that brings the trait with a function that is missing.
    fn import_of_trait(&self, module: String, trait_name: String) -> Hint {
        Hint {
            message: format!(
                "the trait `{trait_name}` of `{module}` has this function, and this module does \
                 not import it: write `import {module} ({trait_name})`"
            ),
            edits: vec![Edit::Import {
                file: self.item.file,
                path: module,
                name: Some(trait_name),
            }],
        }
    }

    /// Says that a trait is not the one that has its name here.
    pub(crate) fn hidden(&self, of: ItemId) -> String {
        hidden(&self.context, of)
    }

    /// What to write so that a type parameter implements the trait `of`.
    pub(crate) fn how_to_ask_for(&self, parameter: ParamId, ofs: &[ItemId]) -> String {
        let within = Within {
            signature: self.signature,
            clauses: &self.clause_types,
        };
        how_to_ask_for(&self.context, within, parameter, ofs)
    }

    /// `Shape.area`
    pub(crate) fn function_of_trait(
        &mut self,
        id: ExprId,
        of: ItemId,
        name: Symbol,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        if let Some(member) = member(of, name, &self.context)
            && self.can_call(of, name)
        {
            return self.function(id, member.item, node);
        }
        let (of_name, text) = (self.text(of.name), self.text(name));
        let message = format!("the trait `{of_name}` has no function called `{text}`");
        let report = Report::new(SpecRule::EXP_39, self.place(node), message);
        let declared = self.context.declared_trait(of);
        let members = declared.iter().flat_map(|declared| &declared.members);
        let members = members.filter(|member| self.can_call(of, member.name));
        let names = members.map(|member| self.text(member.name));
        let error = self.report(asterion_resolve::did_you_mean(report, &text, names));
        Err(self.poison(error))
    }

    /// `T.unit`
    // [TYP-37]
    pub(crate) fn function_of_parameter(
        &mut self,
        id: ExprId,
        of: ParamId,
        name: Symbol,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        if functions::is_row(self.item, self.signature, of, &self.context) {
            let message = "this type parameter is for effects, so it cannot be used as a type";
            let error = self.report(Report::new(SpecRule::EFF_38, self.place(node), message));
            return Err(self.poison(error));
        }
        let ty = self.unifier.types.add(Ty::Param(of));
        if let Some(found) = self.function_on(id, ty, name, node) {
            return found;
        }
        let message = format!(
            "`{}` has no function `{}`",
            self.writer().text(ty),
            self.text(name)
        );
        let report = Report::new(SpecRule::TYP_37, self.place(node), message);
        let report = self.with_advice_about_traits(report, ty, name, CalledOn::Type);
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// `Square.unit`
    // [EXP-40], [TYP-37]
    pub(crate) fn function_of_type(
        &mut self,
        id: ExprId,
        ty: TyId,
        name: Symbol,
        node: NodeId,
    ) -> Result<Callable, TyId> {
        if let Some(error) = self.unifier.error_in(ty) {
            return Err(self.poison(error));
        }
        let of_type = self.function_of(ty, name, CalledOn::Type);
        if let OfType::Function(found) = of_type {
            // The type only says where the function is. In `Queue.new()`, nobody has to know the
            // `T` of `Queue[T]`, because `new` has type parameters of its own.
            let open = self.unifier.variables_in(ty);
            self.unifier.discard(&open);
            return self.function(id, found.id, node);
        }
        if let Some(found) = self.function_on(id, ty, name, node) {
            return found;
        }
        // [EXP-64]
        if let OfType::Other(other) = of_type {
            let error = self.function_of_other_type(other.id, ty, node);
            return Err(self.poison(error));
        }
        let report = self.no_such_function(ty, name, node, None);
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// A function of a trait that is called on a type. Returns `None` if no trait has it.
    fn function_on(
        &mut self,
        id: ExprId,
        ty: TyId,
        name: Symbol,
        node: NodeId,
    ) -> Option<Result<Callable, TyId>> {
        let found = self.trait_function(ty, name, CalledOn::Type, node)?;
        let callable = found.and_then(|found| self.function(id, found, node));
        // The first type parameter of a trait function is `Self`.
        if callable.is_ok()
            && let Some(last) = self.found.functions.last()
            && let Some(own) = last.used.arguments.first()
        {
            let _is_new = self.unifier.unify(*own, ty);
            // `Self` can decide what `Self.Item` in the result is.
            self.settle_associated_types();
        }
        Some(callable)
    }
}

/// Says that a trait is not the one that has its name here.
pub(crate) fn hidden(context: &Context<'_>, of: ItemId) -> String {
    let of = context.text(of.name);
    format!(
        "this function needs the trait `{of}`, but something else in this module is called `{of}`; \
         give that another name"
    )
}

/// The declaration in which a type parameter is used.
#[derive(Clone, Copy)]
pub(crate) struct Within<'state> {
    /// Its signature, with the type parameters of the clauses in its code.
    pub(crate) signature: &'state Signature,
    pub(crate) clauses: &'state [ClauseTypes],
}

/// What to write so that a type parameter implements the traits `ofs`, which are the traits that
/// the code needs of it, the first one first.
pub(crate) fn how_to_ask_for(
    context: &Context<'_>,
    within: Within<'_>,
    parameter: ParamId,
    ofs: &[ItemId],
) -> String {
    let Some(first) = ofs.first().copied() else {
        return String::new();
    };
    if let Some(hidden_one) = ofs.iter().find(|of| context.is_hidden(**of)) {
        return hidden(context, *hidden_one);
    }
    let around = within.signature.enclosing.map(|enclosing| enclosing.item);
    let around = around.filter(|item| context.declared_trait(*item).is_some());
    // The first type parameter in a trait is `Self` (TYP-36).
    if let Some(declared) = around.filter(|_| parameter.position() == 0) {
        let (name, of) = (context.text(declared.name), context.text(first.name));
        return format!("to require this of all implementations, write `trait {name}: {of}`");
    }
    let names: Vec<_> = ofs.iter().map(|of| context.text(of.name)).collect();
    let of = names.join(" + ");
    let position = parameter.position();
    let generic = within.signature.generics.get(position);
    let name = generic.map_or_else(String::new, |generic| context.text(generic.name));
    // A type parameter of an operation in a clause is declared with the operation (EFF-02).
    let mut clauses = within.clauses.iter();
    let clause = clauses
        .find(|clause| (clause.first..clause.first + clause.generics.len()).contains(&position));
    if let Some(clause) = clause {
        let (operation, effect) = (
            context.text(clause.operation),
            context.text(clause.effect.name),
        );
        return format!(
            "write `{name}: {of}` where `{name}` is declared, at the operation `{operation}` of the \
             effect `{effect}`"
        );
    }
    format!("write `{name}: {of}` where `{name}` is declared")
}
