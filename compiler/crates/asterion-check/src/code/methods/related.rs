//! What was probably meant by a function that a type does not have.

use asterion_diag::Report;
use asterion_resolve::{
    Definition, Expr, ExprId, Item, Listing, Primitive, Signature, SignatureKind, TypeDefinition,
    TypeId, TypeRef, Visibility,
};
use asterion_span::{FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use super::MethodCall;
use super::foreign;
use super::found::conversion;
use crate::checker::Checker;
use crate::traits::calls::Form;
use crate::traits::functions;
use crate::traits::search::Search;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    pub(super) fn no_function(&self, ty: TyId, name: Symbol) -> String {
        let (text, ty) = (self.text(name), self.name_of_type(ty));
        format!("there is no function `{text}` for the type `{ty}`")
    }

    /// The report about a function that neither the module of a type nor its traits have.
    pub(crate) fn no_such_function(
        &mut self,
        ty: TyId,
        name: Symbol,
        form: Form,
        node: NodeId,
    ) -> Report {
        let (text, type_name) = (self.text(name), self.name_of_type(ty));
        // One that can be used here takes something else first (EXP-64).
        let homes = self.homes(ty).into_iter();
        let mut homes = homes.filter(|home| self.usable_function(*home, name).is_none());
        let hidden = homes.find_map(|module| self.function_of_module(module, name));
        let hidden =
            hidden.filter(|item| !self.context.program().is_internal(item, self.item.file));
        let message = match hidden.map(|item| item.visibility) {
            Some(Visibility::Package) => {
                format!("`{text}` can only be used inside of the package of `{type_name}`")
            }
            Some(Visibility::Private | Visibility::Public) => {
                format!("`{text}` is private to the module of `{type_name}`")
            }
            None => self.no_function(ty, name),
        };
        let report = Report::new(form.rule(), self.place(node), message);
        if hidden.is_some() {
            return report;
        }
        if form == Form::Value && self.has_field(ty, name) {
            let report = report.note(self.advice_for_called_field(ty, name));
            let names = self.own_names(ty, &text);
            let called: Vec<_> = names
                .iter()
                .map(|name| self.example_call(ty, name))
                .collect();
            return match &called[..] {
                [] => report,
                called => report.note(format!("there is also `{}`", called.join("` and `"))),
            };
        }
        if let Ty::Primitive(from) = *self.unifier.get(ty)
            && let Some(note) = conversion(from, &text)
        {
            let report = Report::new(SpecRule::TYP_46, self.place(node), report.message());
            return report.note(note);
        }
        if let Some(advice) = self.advice_for_function(ty, &text) {
            let others = self.other_names(ty, &text);
            return asterion_resolve::with_names(report.note(advice), &text, &others);
        }
        if form == Form::Value
            && let Some(advice) = self.advice_from_elements(ty, name)
        {
            return report.note(advice);
        }
        if let Some(advice) = self.advice_about_library(&report, ty, name, form) {
            return advice;
        }
        let with_traits = self.with_advice_about_traits(report.clone(), ty, name, form);
        if with_traits != report {
            return with_traits;
        }
        self.with_nearest(report, ty, &text)
    }

    /// The report with the functions of a type that no program can change, if every trait with a function
    /// `name` is of the library too: `Iter.find` was not meant by `Zone.find`. `None` if the traits say
    /// more, such as that the type has no order.
    // [MOD-32]
    fn advice_about_library(
        &mut self,
        report: &Report,
        ty: TyId,
        name: Symbol,
        form: Form,
    ) -> Option<Report> {
        let modules = self.context.program().modules;
        let is_built_in = matches!(
            self.unifier.get(ty),
            Ty::Primitive(_) | Ty::Tuple(_) | Ty::Function(_)
        );
        let is_changeable = !is_built_in
            && self
                .home(ty)
                .is_none_or(|file| !modules.is_in_library(file));
        let traits = self.traits_with(name, form);
        let first = *traits.first()?;
        if is_changeable || !traits.iter().all(|of| modules.is_in_library(of.file)) {
            return None;
        }
        // A name that a trait has is no typing mistake for one of another trait, as `map` for `max`.
        let names = self.functions_about(ty);
        let advice =
            asterion_resolve::nearest(report.clone(), &self.text(name), &names, Listing::Few);
        let is_about_loops = Some(first) == self.context.prelude_trait("Iter");
        let says_enough = advice != *report || (is_about_loops && !self.can_implement(ty, "Iter"));
        says_enough.then_some(advice)
    }

    /// What to write in place of `value.body()`, where `body` is a field.
    fn advice_for_called_field(&self, ty: TyId, name: Symbol) -> String {
        let text = self.text(name);
        let declared = if let Ty::Named(item, _) = *self.unifier.get(ty) {
            self.context.declared(item)
        } else {
            None
        };
        let is_function = declared.is_none_or(|declared| {
            let TypeDefinition::Record(fields) = declared.definition else {
                return true;
            };
            let mut fields = fields.iter();
            fields.any(|field| {
                let written = without_modes(declared.signature, field.ty);
                field.name == name && matches!(written, TypeRef::Function(_) | TypeRef::Param(_))
            })
        });
        if is_function {
            format!("to call the function in the field, write `(value.{text})(...)`")
        } else {
            format!("`{text}` is a field, so write `value.{text}`")
        }
    }

    /// What people mean by the function `written` of the type `ty` who know another language.
    // [MOD-32]
    fn advice_for_function(&self, ty: TyId, written: &str) -> Option<String> {
        if written == "to_string" {
            // [EXP-28]
            let advice = "the text of a value for people is `value.display()`, or `\"${value}\"`";
            return Some(advice.to_owned());
        }
        if ["clone", "copy", "deepcopy"].contains(&written) {
            // [EXP-07]
            let advice =
                "a value never changes, so nothing has to be copied: write `let other = value`";
            return Some(advice.to_owned());
        }
        let others = self.other_names(ty, written);
        let called = asterion_resolve::called(written, &others);
        let called = called.map(|called| match &others[..] {
            [only] => format!("{called}, as in `{}`", self.example_call(ty, only)),
            _ => called,
        });
        // A type of the program can have the name of one of the library.
        let modules = self.context.program().modules;
        let is_of_library = self.home(ty).is_none_or(|file| modules.is_in_library(file));
        called.or_else(|| {
            let advice = foreign::advice(&self.name_of_type(ty), written);
            advice.filter(|_| is_of_library).map(str::to_owned)
        })
    }

    /// How a function that only arrays have is called for the elements of a set, or for the characters
    /// of a text.
    // [MOD-32]
    fn advice_from_elements(&mut self, ty: TyId, name: Symbol) -> Option<String> {
        let string = self.unifier.types.primitive(Primitive::String);
        if matches!(self.unifier.get(ty), Ty::Array(_)) {
            return None;
        }
        let (what, elements) = if ty == string {
            ("the characters are an array", "value.chars()")
        } else if self.can_implement(ty, "Iter") {
            ("an array has it", "value.to_array()")
        } else {
            return None;
        };
        let array = self.unifier.types.add(Ty::Array(string));
        let text = self.text(name);
        let mut modules = self.modules_of(array);
        let is_there = modules.any(|module| self.function_of_module(module, name).is_some())
            || self.trait_function_named(array, &text).is_some();
        let names = if is_there {
            vec![text]
        } else {
            self.other_names(array, &text)
        };
        let call = self.example_call(array, names.first()?);
        let after = call.strip_prefix("value")?;
        Some(format!("{what}: `{elements}{after}`"))
    }

    /// Whether a type implements a trait of the prelude, or can once all of it is known, as the range in
    /// `(0..9).take(2)`.
    fn can_implement(&mut self, ty: TyId, trait_name: &str) -> bool {
        let Some(of) = self.context.prelude_trait(trait_name) else {
            return false;
        };
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        matches!(search.is_possible(ty, of), Ok(true))
    }

    /// The names of the functions in the modules of the type `ty` that take or give it.
    fn functions_about(&self, ty: TyId) -> Vec<String> {
        let mut names = Vec::new();
        for module in self.modules_of(ty) {
            let functions = self.functions_of_module(module).into_iter();
            let about_it = functions.filter(|item| self.mentions(*item, ty));
            let found = about_it.map(|item| self.text(item.name));
            let found: Vec<_> = found.filter(|name| !names.contains(name)).collect();
            names.extend(found);
        }
        names
    }

    /// Adds the names of functions of the type `ty` that are close to `written`.
    // [MOD-32]
    fn with_nearest(&self, report: Report, ty: TyId, written: &str) -> Report {
        let names = self.functions_about(ty);
        // Those of traits are too many for a list, but one of them can have been mistyped.
        let from_traits = self.names_from_traits(ty);
        let every = [&names[..], &from_traits[..]].concat();
        let close = asterion_resolve::nearest(report.clone(), written, &every, Listing::Close);
        if close != report {
            return close;
        }
        // Nobody has to be told what is in the same file.
        let all = if self.home(ty) == Some(self.item.file) {
            Listing::Close
        } else {
            Listing::Few
        };
        asterion_resolve::nearest(report, written, &names, all)
    }

    /// How a function of the type `ty` is called: `value.skip(count)`, or `Map.new()` if it takes no
    /// value of the type.
    pub(super) fn example_call(&self, ty: TyId, name: &str) -> String {
        let symbol = self.context.program().symbols.intern(name);
        let mut modules = self.modules_of(ty);
        let function = modules.find_map(|module| Some(self.function_of_module(module, symbol)?.id));
        let function = function.or_else(|| self.trait_function_named(ty, name));
        let signature = function.and_then(|function| (self.context.signatures)(function));
        let mut parameters = Vec::new();
        if let Some(signature) = signature
            && let SignatureKind::Function(declared) = &signature.kind
        {
            let needed = declared.parameters.iter();
            let needed = needed.filter(|parameter| parameter.default.is_none());
            parameters.extend(needed.map(|parameter| {
                if let TypeRef::Function(_) = without_modes(signature, parameter.ty) {
                    "fn(...) ...".to_owned()
                } else {
                    self.text(parameter.name)
                }
            }));
        }
        let first = function.and_then(|function| self.first_type(function));
        let is_on_value = first.is_some_and(|first| self.is_head(first, ty))
            || function.is_some_and(|function| functions::takes_self(function, &self.context));
        let (before, given) = match parameters.split_first() {
            Some((_, others)) if is_on_value => ("value".to_owned(), others),
            _ if matches!(self.unifier.get(ty), Ty::Array(_)) => {
                ("Array".to_owned(), &parameters[..])
            }
            _ => (self.name_of_type(ty), &parameters[..]),
        };
        format!("{before}.{name}({})", given.join(", "))
    }

    /// Adds the variant of a type that may have been meant.
    pub(crate) fn with_variant(
        &self,
        report: Report,
        written: &str,
        item: Option<&Item>,
    ) -> Report {
        let (program, file) = (self.context.program(), self.item.file);
        match item {
            Some(item) => asterion_resolve::with_variant(report, written, item, &program, file),
            None => report,
        }
    }

    /// What the functions of the type `ty` are called that people may call `written`.
    pub(super) fn other_names(&self, ty: TyId, written: &str) -> Vec<String> {
        let program = self.context.program();
        let mut names = Vec::new();
        for module in self.modules_of(ty) {
            let others = program
                .known_as(module, written, self.item.file)
                .into_iter();
            let functions = others.filter(|other| {
                let function = self.function_of_module(module, other.name);
                function.is_some_and(|function| self.mentions(function.id, ty))
            });
            let found = functions.map(|other| self.text(other.name));
            let found: Vec<_> = found.filter(|name| !names.contains(name)).collect();
            names.extend(found);
        }
        if names.is_empty() {
            names = self.other_names_from_traits(ty, written);
        }
        names
    }

    /// How the functions of the type `ty` are called that people may call `written`, such as
    /// `value.plus(duration)`.
    pub(crate) fn calls_for(&self, ty: TyId, written: &str) -> Vec<String> {
        let names = self.other_names(ty, written).into_iter();
        names.map(|name| self.example_call(ty, &name)).collect()
    }

    /// The modules with the functions of a type.
    pub(super) fn modules_of(&self, ty: TyId) -> impl Iterator<Item = FileId> {
        let homes = self.homes(ty);
        let mut own = self.own_modules(ty);
        own.retain(|own| !homes.contains(own));
        homes.into_iter().chain(own)
    }

    /// The name of a type, without what is in the brackets of a declared one.
    pub(super) fn name_of_type(&self, ty: TyId) -> String {
        match self.unifier.get(ty) {
            Ty::Named(owner, _) => self.text(owner.name),
            Ty::Array(_)
            | Ty::Primitive(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => self.writer().text(ty),
        }
    }

    /// What to write instead of `value.name`, if the type `ty` has a function `name` or another
    /// name for it.
    pub(crate) fn advice_for_field(&self, ty: TyId, name: Symbol) -> Option<String> {
        let text = self.text(name);
        let mut modules = self.modules_of(ty);
        if modules.any(|module| self.function_of_module(module, name).is_some()) {
            return Some(format!("`{text}` is a function, so write `.{text}()`"));
        }
        let others = self.other_names(ty, &text);
        let others: Vec<_> = others.iter().map(|other| format!("{other}()")).collect();
        asterion_resolve::called(&text, &others)
    }

    /// The error for `path.name(path)`, where a variable `path` hides the module with the function.
    /// `None` if the code before the dot is something else.
    // [MOD-24]
    pub(super) fn hidden_module(&self, call: MethodCall<'_>) -> Option<Report> {
        let Expr::Local(local) = self.body.expressions[call.receiver].content else {
            return None;
        };
        let variable = self.body.locals[local].name;
        let Some(Definition::Module(file)) = self.context.names.own.find(variable) else {
            return None;
        };
        let modules = self.context.program().modules;
        self.usable_function(file, call.name)?;
        let (text, function) = (self.text(variable), self.text(call.name));
        let what = if self.body.parameters.contains(&local) {
            "parameter"
        } else {
            "variable"
        };
        let message = format!(
            "`{text}` is a {what} here, and not the module `{}`",
            modules.path_of(file).unwrap_or_default()
        );
        let place = self.place(self.node(call.receiver));
        let note = format!(
            "give the {what} another name, so that `{text}.{function}(...)` is the function of the module"
        );
        Some(Report::new(SpecRule::MOD_24, place, message).note(note))
    }

    /// Says how to call a function `name` that is not in the module of the type `ty`, but in this
    /// module or in one that it imports.
    // [EXP-39]
    pub(super) fn function_beside(&mut self, call: MethodCall<'_>, ty: TyId) -> Option<String> {
        let names = self.context.names;
        let direct = match names.find(call.name) {
            Some(Definition::Function(item)) => {
                Some(item).filter(|item| self.can_be_called_with(*item, ty))
            }
            _ => None,
        };
        let text = self.text(call.name);
        if let Some(of) = direct.and_then(|item| self.lacks_a_trait(item, ty)) {
            let of = self.text(of.name);
            let ty = self.writer().text(ty);
            return Some(format!(
                "`{text}` is for types with `{of}`, which `{ty}` does not implement"
            ));
        }
        let path = direct.map(|_| text.clone()).or_else(|| {
            let mut imported = names.own.names().iter();
            imported.find_map(|name| {
                let Some(Definition::Module(file)) = names.own.find(*name) else {
                    return None;
                };
                let item = self.function_of_module(file, call.name)?;
                self.can_be_called_with(item.id, ty)
                    .then(|| format!("{}.{text}", self.text(*name)))
            })
        })?;
        let value = self.receiver_text(call.receiver);
        let more = if call.arguments.is_empty() {
            ""
        } else {
            ", ..."
        };
        Some(format!(
            "only functions of the module of `{}` are called with a dot: write `{path}({value}{more})`",
            self.name_of_type(ty)
        ))
    }

    /// Whether code in this file can call a function with a value of the type `ty`.
    fn can_be_called_with(&self, function: ItemId, ty: TyId) -> bool {
        let program = self.context.program();
        let found = program.item(function);
        found.is_some_and(|found| found.visible_to(self.item.file, program.modules))
            && self.takes_first(function, ty)
    }

    /// The name of a variable, or a word for any other code.
    fn receiver_text(&self, receiver: ExprId) -> String {
        let Expr::Local(local) = self.body.expressions[receiver].content else {
            return "value".to_owned();
        };
        let name = self.written_name(local).map(|name| self.text(name));
        name.unwrap_or_else(|| "value".to_owned())
    }

    /// Whether the first parameter of a function takes values of the type `ty`, without a look at
    /// what is in its brackets.
    fn takes_first(&self, function: ItemId, ty: TyId) -> bool {
        let first = self.first_type(function);
        first.is_some_and(|first| matches!(first, TypeRef::Param(_)) || self.is_head(first, ty))
    }

    /// The type of the first parameter of a function.
    pub(super) fn first_type(&self, function: ItemId) -> Option<&TypeRef> {
        let signature = (self.context.signatures)(function)?;
        let SignatureKind::Function(declared) = &signature.kind else {
            return None;
        };
        Some(without_modes(signature, declared.parameters.first()?.ty))
    }

    /// Whether a type is somewhere in the signature of a function.
    fn mentions(&self, function: ItemId, ty: TyId) -> bool {
        let signature = (self.context.signatures)(function);
        signature.is_none_or(|signature| {
            let mut types = signature.types.iter();
            types.any(|(_, written): (TypeId, _)| self.is_head(&written.content, ty))
        })
    }

    /// Whether two types are the same without what is in their brackets.
    pub(super) fn is_head(&self, written: &TypeRef, ty: TyId) -> bool {
        match (written, self.unifier.get(ty)) {
            (TypeRef::Named(one, _), Ty::Named(other, _)) => one == other,
            (TypeRef::Primitive(one), Ty::Primitive(other)) => one == other,
            (TypeRef::Array(_), Ty::Array(_)) => true,
            _ => false,
        }
    }
}

/// A type without words such as `local` before it.
pub(super) fn without_modes(signature: &Signature, ty: TypeId) -> &TypeRef {
    let mut content = &signature.types[ty].content;
    while let TypeRef::WithModes(_, inner) | TypeRef::Own(inner) = content {
        content = &signature.types[*inner].content;
    }
    content
}
