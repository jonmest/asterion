//! Calls with a dot, such as `order.total()` (section 11 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId, Item, ItemKind, PackageId, Primitive, Visibility};
use asterion_span::{FileId, ItemId, NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checked::Evidence;
use crate::checker::Checker;
use crate::code::calls::Call;
use crate::traits::calls::Form;
use crate::traits::search::Search;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

/// The parts of a call with a dot (`receiver.name(arguments)`).
#[derive(Clone, Copy)]
pub(crate) struct MethodCall<'arguments> {
    pub(crate) id: ExprId,
    pub(crate) receiver: ExprId,
    pub(crate) name: Symbol,
    pub(crate) arguments: &'arguments [Argument],
}

impl<'arguments> MethodCall<'arguments> {
    pub(crate) fn new(
        id: ExprId,
        receiver: ExprId,
        name: Symbol,
        arguments: &'arguments [Argument],
    ) -> Self {
        Self {
            id,
            receiver,
            name,
            arguments,
        }
    }
}

impl<'program> Checker<'program, '_> {
    // [EXP-39]
    pub(crate) fn method_call(&mut self, call: MethodCall<'_>, want: Option<Want>) -> TyId {
        let MethodCall {
            id,
            receiver,
            name,
            arguments,
        } = call;
        let ty = self.expr(receiver, None);
        let callable = match self.method(ty, receiver, name, self.node(id)) {
            Ok(item) => self.function(id, item, self.node(id)),
            Err(error) => Err(error),
        };
        let callable = match callable {
            Ok(callable) => callable,
            Err(error) => {
                self.check_alone(arguments);
                return error;
            }
        };
        let Some(first) = callable.parameters.first().copied() else {
            let name = self.text(name);
            let message = format!("`{name}` has no parameters, so it cannot be called on a value");
            return self.fail(SpecRule::EXP_39, self.node(id), message);
        };
        let names = callable.names.as_ref();
        let because = Because::Argument {
            function: callable.name,
            parameter: names.and_then(|names| names.first()).copied(),
            callee: callable.item,
            position: 0,
        };
        self.expect(ty, Want { ty: first, because }, self.node(receiver));
        if callable.local.first() == Some(&false) {
            self.found.passed.kept.insert(receiver);
        }
        self.settle_associated_types();
        let call = Call {
            id,
            arguments,
            want,
            taken: 1,
        };
        self.finish_call(call, &callable)
    }

    /// Finds the function `name` in the module that declares the type of the receiver, or in the
    /// traits that the type implements.
    fn method(
        &mut self,
        ty: TyId,
        receiver: ExprId,
        name: Symbol,
        node: NodeId,
    ) -> Result<ItemId, TyId> {
        let text = self.text(name);
        self.check_closures_for(ty);
        if let Ty::Error(_) = self.unifier.get(ty) {
            return Err(ty);
        }
        let ty = self.unifier.use_number_default(ty);
        if self.unifier.kind(ty) == Some(VariableKind::Any) {
            let need = format!(" before `.{text}()`");
            return Err(self.needs_type(SpecRule::EXP_39, self.node(receiver), ty, &need));
        }
        if let Some(found) = self.module_function(ty, name) {
            return Ok(found);
        }
        if let Some(found) = self.trait_function(ty, name, Form::Value, node) {
            return found;
        }
        let report = self.no_such_function(ty, name, Form::Value, node);
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// The report about a function that neither the module of a type nor its traits have.
    pub(crate) fn no_such_function(
        &mut self,
        ty: TyId,
        name: Symbol,
        form: Form,
        node: NodeId,
    ) -> Report {
        let rule = form.rule();
        let report = match *self.unifier.get(ty) {
            Ty::Named(..) | Ty::Primitive(_) | Ty::Array(_) => {
                let report = self.missing_function(ty, name, rule, node);
                report.unwrap_or_else(|| self.no_function(ty, name, rule, node))
            }
            Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => self.no_function(ty, name, rule, node),
        };
        if form == Form::Value && self.has_field(ty, name) {
            let text = self.text(name);
            let advice = format!("to call the function in the field, write `(value.{text})(...)`");
            return report.note(advice);
        }
        let report = if form == Form::Value
            && let Some(advice) = self.related_methods(ty, name)
        {
            report.note(advice)
        } else {
            report
        };
        self.with_advice_about_traits(report, ty, name, form)
    }

    /// Suggests functions of a type with a name that is close to `name` or another name for it.
    fn related_methods(&self, ty: TyId, name: Symbol) -> Option<String> {
        let text = self.text(name);
        if !is_count_name(&text) {
            return None;
        }
        let modules = [self.home(ty), self.own_module(ty)].into_iter().flatten();
        if modules
            .clone()
            .any(|module| self.function_of_module(module, name).is_some())
        {
            return None;
        }
        let mut names = Vec::new();
        for module in modules {
            let items = (self.context.program().trees)(module).items.iter();
            for item in items {
                let visible = item.visible_to(self.item.file, self.context.program().modules);
                let candidate = self.text(item.id.name);
                if is_function(&item.kind)
                    && visible
                    && is_count_name(&candidate)
                    && !names.contains(&candidate)
                {
                    names.push(candidate);
                }
            }
        }
        if names.is_empty() {
            return None;
        }
        let listed: Vec<String> = names.iter().map(|name| format!("`{name}()`")).collect();
        let type_name = if let Ty::Named(owner, _) = self.unifier.get(ty) {
            self.text(owner.name)
        } else {
            self.writer().text(ty)
        };
        Some(format!(
            "the functions of `{type_name}` that count are {}",
            listed.join(" and ")
        ))
    }

    /// What to write when an expression that gives back a new array is ignored (EXP-45).
    pub(crate) fn ignored_advice(&self, value: ExprId, ty: TyId) -> String {
        if matches!(self.unifier.get(ty), Ty::Array(_))
            && let Expr::MethodCall { receiver, name, .. } = &self.body.expressions[value].content
            && let Expr::Local(local) = self.body.expressions[*receiver].content
        {
            let variable = self.text(self.body.locals[local].name);
            let function = self.text(*name);
            return format!(
                "the function gives back a new array; write `{variable} = {variable}.{function}(...)`"
            );
        }
        "write `let _ = ...` to ignore it on purpose".to_owned()
    }

    /// `sql"a ${x}"`, which calls `sql` with the pieces of text and the values.
    // [EXP-29]
    pub(crate) fn template(
        &mut self,
        id: ExprId,
        function: ExprId,
        arguments: &[Argument],
        want: Option<Want>,
    ) -> TyId {
        let callable = match self.callable(function, want, arguments) {
            Ok(callable) => callable,
            Err(error) => {
                self.check_alone(arguments);
                return error;
            }
        };
        let node = self.node(function);
        let string = self.unifier.types.primitive(Primitive::String);
        let text = self.unifier.types.add(Ty::Array(string));
        let value = self.unknown_element(node);
        let values = self.unifier.types.add(Ty::Array(value));
        let fits = if let [first, second] = callable.parameters[..] {
            self.unifier.unify(first, text).is_ok() && self.unifier.unify(second, values).is_ok()
        } else {
            false
        };
        if !fits {
            self.check_alone(arguments);
            let message = "the function before a text takes the pieces of text and the values, as \
                           in `fn sql(text: Array[String], values: Array[SqlValue])`";
            return self.fail(SpecRule::EXP_29, node, message);
        }
        let call = Call {
            id,
            arguments,
            want,
            taken: 0,
        };
        self.finish_call(call, &callable)
    }

    /// A value in `sql"${id}"`. It goes through the function `embed` of the type that is wanted, if
    /// the module of that type has one.
    // [EXP-29]
    pub(crate) fn embedded(&mut self, id: ExprId, value: ExprId, want: Option<Want>) -> TyId {
        let name = self.context.program().symbols.intern("embed");
        let embed = want.and_then(|want| self.module_function(want.ty, name));
        let Some(embed) = embed else {
            self.found.passed.stored.insert(value);
            return self.expr(value, want);
        };
        let node = self.node(id);
        let callable = match self.function(id, embed, node) {
            Ok(callable) => callable,
            Err(error) => {
                self.expr(value, None);
                return error;
            }
        };
        let label = None;
        let arguments = [Argument { label, value, node }];
        let call = Call {
            id,
            arguments: &arguments,
            want,
            taken: 0,
        };
        self.finish_call(call, &callable)
    }

    /// The function `name` in the module that declares a type, if code in this file can use it.
    pub(crate) fn module_function(&self, ty: TyId, name: Symbol) -> Option<ItemId> {
        let in_home = self.function_of_module(self.home(ty)?, name);
        let in_own = || self.function_of_module(self.own_module(ty)?, name);
        let found = in_home.or_else(in_own)?;
        let modules = self.context.program().modules;
        found
            .visible_to(self.item.file, modules)
            .then_some(found.id)
    }

    /// The function that turns a number of one type into another, when both are known types.
    pub(crate) fn conversion_advice(&self, found: TyId, want: TyId) -> Option<String> {
        let (Ty::Primitive(from), Ty::Primitive(to)) =
            (self.unifier.get(found), self.unifier.get(want))
        else {
            return None;
        };
        let items = (self.context.program().trees)(self.home(found)?)
            .items
            .iter();
        let modules = self.context.program().modules;
        let functions = items
            .filter(|item| is_function(&item.kind) && item.visible_to(self.item.file, modules));
        let names: Vec<_> = functions.map(|item| self.text(item.id.name)).collect();
        conversion(*from, &format!("to_{}", to.name()), &names)
    }

    /// How to turn a value into text, when a `String` was wanted and the value has a type that
    /// can be shown as text.
    pub(crate) fn text_advice(&mut self, found: TyId, want: TyId) -> Option<String> {
        let wanted = matches!(self.unifier.get(want), Ty::Primitive(Primitive::String));
        let found = self.unifier.resolve(found);
        if wanted && self.unifier.kind(found).is_some() {
            // A number that is not decided yet is `i32` or `f64`, and both have `Display`.
            let advice = "a number can be shown as text: write `value.display()` or `\"${value}\"`";
            return Some(advice.to_owned());
        }
        let is_known = self.unifier.error_in(found).is_none()
            && !matches!(self.unifier.get(found), Ty::Variable(_));
        if !wanted || !is_known {
            return None;
        }
        if self.implements(found, "Display") {
            let name = self.writer().text(found);
            let advice = format!(
                "`{name}` can be shown as text: write `value.display()` or `\"${{value}}\"`"
            );
            return Some(advice);
        }
        self.debug_advice(found)
    }

    /// How to show a value as text for developers, if its type implements `Debug` (TYP-50). The
    /// message for a type without `Display`, such as an array, says it.
    pub(crate) fn debug_advice(&mut self, ty: TyId) -> Option<String> {
        if !self.implements(ty, "Debug") {
            return None;
        }
        let name = self.writer().text(ty);
        Some(format!(
            "`{name}` can be shown as text for developers: write `value.debug()`"
        ))
    }

    /// Whether `ty` implements the trait of the prelude with this name.
    fn implements(&mut self, ty: TyId, trait_name: &str) -> bool {
        let Some(of) = self.context.prelude_trait(trait_name) else {
            return false;
        };
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        search
            .find(ty, of)
            .is_ok_and(|found| found != Evidence::Error)
    }

    /// The module with the functions of a type. Types that are built into the language have one in
    /// the standard library (MOD-19).
    fn home(&self, ty: TyId) -> Option<FileId> {
        match *self.unifier.get(ty) {
            Ty::Named(owner, _) => Some(owner.file),
            Ty::Primitive(primitive) => self.context.program().modules.find(&primitive.module()),
            Ty::Array(_) => self.context.program().modules.find("std/array"),
            Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Tuple(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Error(_)
            | Ty::Variable(_) => None,
        }
    }

    /// The module of its own that a type of the standard library has for its functions, such as
    /// `std/option`. `Option` and `Result` are declared in the prelude, where two types cannot
    /// both have a function `map` (MOD-19).
    fn own_module(&self, ty: TyId) -> Option<FileId> {
        let Ty::Named(owner, _) = *self.unifier.get(ty) else {
            return None;
        };
        let modules = self.context.program().modules;
        if modules.package_of(owner.file) != PackageId::LIBRARY {
            return None;
        }
        modules.find(&format!("std/{}", self.text(owner.name).to_lowercase()))
    }

    fn function_of_module(&self, module: FileId, name: Symbol) -> Option<&'program Item> {
        let tree = (self.context.program().trees)(module);
        tree.named(name).filter(|item| is_function(&item.kind))
    }

    /// The report about a function that a type without a module does not have.
    fn no_function(&self, ty: TyId, name: Symbol, rule: SpecRule, node: NodeId) -> Report {
        let (text, ty) = (self.text(name), self.writer().text(ty));
        let message = format!("there is no function `{text}` for the type `{ty}`");
        Report::new(rule, self.place(node), message)
    }

    /// The report about a function that the module of a type does not have. Returns `None` if the type
    /// has no module.
    fn missing_function(
        &self,
        ty: TyId,
        name: Symbol,
        rule: SpecRule,
        node: NodeId,
    ) -> Option<Report> {
        let module = self.home(ty)?;
        let text = self.text(name);
        let type_name = if let Ty::Named(owner, _) = self.unifier.get(ty) {
            self.text(owner.name)
        } else {
            self.writer().text(ty)
        };
        // One that can be used here would have been found.
        let hidden = self.function_of_module(module, name);
        let is_private = hidden.is_some();
        let message = if hidden.is_some_and(|item| item.visibility == Visibility::Package) {
            format!("`{text}` can only be used inside of the package of `{type_name}`")
        } else if is_private {
            format!("`{text}` is private to the module of `{type_name}`")
        } else {
            format!("there is no function `{text}` for the type `{type_name}`")
        };
        let report = Report::new(rule, self.place(node), message);
        if is_private {
            return Some(report);
        }
        let items = (self.context.program().trees)(module).items.iter();
        let modules = self.context.program().modules;
        let functions = items
            .filter(|item| is_function(&item.kind) && item.visible_to(self.item.file, modules));
        let names: Vec<_> = functions.map(|item| self.text(item.id.name)).collect();
        if let Ty::Primitive(from) = *self.unifier.get(ty)
            && let Some(note) = conversion(from, &text, &names)
        {
            let report = Report::new(SpecRule::TYP_46, self.place(node), report.message());
            return Some(report.note(note));
        }
        if text == "to_string" {
            // [EXP-28]
            let advice = "the text of a value for people is `value.display()`, or `\"${value}\"`";
            return Some(report.note(advice));
        }
        Some(asterion_resolve::did_you_mean(
            report,
            &text,
            names.into_iter(),
        ))
    }
}

/// What to say about a conversion of a number that does not exist, such as `to_i32` for a
/// `usize`: the one that does, and why it is that one (TYP-46).
fn conversion(from: Primitive, name: &str, names: &[String]) -> Option<String> {
    let to = ["try_to_", "round_to_", "to_"]
        .into_iter()
        .find_map(|start| name.strip_prefix(start))?;
    let to = Primitive::named(to).filter(|to| to.is_number() && from.is_number())?;
    let is_float = from.is_float();
    let (from, to) = (from.name(), to.name());
    let exists = |name: &str| names.iter().any(|known| known == name);
    let (name, why) = if exists(&format!("try_to_{to}")) {
        let fraction = if is_float {
            "drops the fraction, and "
        } else {
            ""
        };
        let why = format!("{fraction}gives `None` for a value that does not fit");
        (
            format!("try_to_{to}"),
            format!("not every `{from}` fits `{to}`, so it {why}"),
        )
    } else if exists(&format!("round_to_{to}")) {
        let why = format!("not every `{from}` is exactly an `{to}`, so it gives the nearest one");
        (format!("round_to_{to}"), why)
    } else if exists(&format!("to_{to}")) {
        let why = format!("every `{from}` fits `{to}`, so it cannot fail");
        (format!("to_{to}"), why)
    } else {
        return None;
    };
    Some(format!("the conversion is `{name}()`: {why}"))
}

fn is_function(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Function | ItemKind::ExternFunction(_))
}

/// Whether `name` is one of the names that functions that count use.
fn is_count_name(name: &str) -> bool {
    let last = name.rsplit('_').next().unwrap_or(name);
    matches!(last, "len" | "length" | "size" | "count")
}
