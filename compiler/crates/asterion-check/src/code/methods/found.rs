//! Calls with a dot, such as `order.total()` (section 11 of the expressions chapter).

use asterion_diag::Report;
use asterion_resolve::{Argument, Expr, ExprId, Item, ItemKind, Primitive};
use asterion_span::{FileId, ItemId, Symbol};
use asterion_spec::SpecRule;
use asterion_spec::library::paths;

use crate::checked::Evidence;
use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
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

/// The parameter that each argument after the value before the dot is for, if nothing is wrong with them.
fn likely_positions(callable: &Callable, arguments: &[Argument]) -> Vec<usize> {
    let names = callable.names.as_deref().unwrap_or_default();
    let mut next = 1;
    let position = |argument: &Argument| {
        if let Some(label) = argument.label {
            let labeled = names.iter().position(|name| *name == label);
            return labeled.unwrap_or(names.len());
        }
        next += 1;
        next - 1
    };
    arguments.iter().map(position).collect()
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
        let ty = self.receiver(receiver, name, ty);
        let callable = match self.method(ty, call) {
            Ok(item) => self.function(id, item, self.node(id)),
            Err(error) => Err(error),
        };
        let callable = match callable {
            // Messages call it as the code does: `map`, and not `Iter.map`.
            Ok(callable) => Callable {
                name: callable.name.map(|_| name),
                ..callable
            },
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
        if arguments.len() >= callable.parameters.len()
            && let Some(report) = self.hidden_module(call)
        {
            self.check_alone(arguments);
            let error = self.report(report);
            return self.poison(error);
        }
        let names = callable.names.as_ref();
        let because = Because::Argument {
            function: callable.name,
            parameter: names.and_then(|names| names.first()).copied(),
            callee: callable.item,
            position: 0,
        };
        if self.unifier.is_unclear(first, ty) {
            // The types that a closure writes for its parameters say which failure is meant.
            let at = likely_positions(&callable, arguments);
            self.use_written_parameters(&callable.parameters, arguments, &at);
        }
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
    fn method(&mut self, ty: TyId, call: MethodCall<'_>) -> Result<ItemId, TyId> {
        let MethodCall { receiver, name, .. } = call;
        let node = self.node(call.id);
        let text = self.text(name);
        self.find_out(ty, self.node(receiver));
        if let Ty::Error(_) = self.unifier.get(ty) {
            return Err(ty);
        }
        let ty = self.unifier.use_number_default(ty);
        if self.unifier.kind(ty) == Some(VariableKind::Any) {
            let need = format!(" before `.{text}()`");
            return Err(self.needs_type(SpecRule::EXP_39, self.node(receiver), ty, &need));
        }
        if let Some(found) = self.function_on_value(ty, name) {
            if self.lacks_a_trait(found, ty)
                && let Some(report) = self.report_own_name(ty, name, node)
            {
                let error = self.report(report);
                return Err(self.poison(error));
            }
            return Ok(found);
        }
        if let Some(found) = self.beside_trait(ty, name, Form::Value, node) {
            return found.map(|beside| beside.function);
        }
        if let Some(found) = self.trait_function(ty, name, Form::Value, node) {
            return found;
        }
        if let Some(error) = self.trait_of_failed_import(name) {
            return Err(self.poison(error));
        }
        let has_field = self.has_field(ty, name);
        let report = if let Some(report) = self.hidden_module(call) {
            report
        } else if !has_field && let Some(report) = self.report_other_first(ty, name, node) {
            self.report_own_name(ty, name, node).unwrap_or(report)
        } else if !has_field && let Some(beside) = self.function_beside(call, ty) {
            let message = self.no_function(ty, name);
            Report::new(SpecRule::EXP_39, self.place(node), message).note(beside)
        } else {
            self.no_such_function(ty, name, Form::Value, node)
        };
        let error = self.report(report);
        Err(self.poison(error))
    }

    /// What to write when an expression that gives back a new value is ignored (EXP-45).
    pub(crate) fn ignored_advice(&self, value: ExprId, ty: TyId) -> String {
        if let Some(note) = self.gap_note(self.node(value)) {
            return note.to_owned();
        }
        self.change_advice(value, ty)
            .unwrap_or_else(|| "write `let _ = ...` to ignore it on purpose".to_owned())
    }

    /// The same for a call such as `items.push(1)`, which changes something in other languages.
    pub(crate) fn change_advice(&self, value: ExprId, ty: TyId) -> Option<String> {
        let (variable, kind) = self.changed_variable(value, ty)?;
        let Expr::MethodCall { name, .. } = self.body.expressions[value].content else {
            return None;
        };
        let function = self.text(name);
        Some(format!(
            "the function gives back a new {kind}; write `{variable} = {variable}.{function}(...)`"
        ))
    }

    /// The variable or the field of one for whose value a call such as `items.push(1)` gives a new one,
    /// and what it is.
    pub(crate) fn changed_variable(&self, value: ExprId, ty: TyId) -> Option<(String, String)> {
        let Expr::MethodCall { receiver, .. } = self.body.expressions[value].content else {
            return None;
        };
        let place = self.written_place(receiver)?;
        let before = self.found.type_of(receiver)?;
        let kind = match (self.unifier.get(before), self.unifier.get(ty)) {
            (Ty::Array(_), Ty::Array(_)) => "array".to_owned(),
            (Ty::Primitive(Primitive::String), Ty::Primitive(Primitive::String)) => {
                "text".to_owned()
            }
            (Ty::Named(before, _), Ty::Named(item, _)) if before == item => {
                format!("`{}`", self.text(item.name))
            }
            _ => return None,
        };
        Some((place, kind))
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
        if let Some(problem) = self.tag_problem(&callable, arguments) {
            self.check_alone(arguments);
            return self.fail(problem.rule, node, problem.message);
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
        self.module_functions(ty, name).first().copied()
    }

    /// The functions `name` of the modules of a type that code in this file can use. The first one
    /// counts, and an index that passes the type on comes after its own module.
    pub(super) fn module_functions(&self, ty: TyId, name: Symbol) -> Vec<ItemId> {
        let homes = self.homes(ty).into_iter();
        let found = homes.filter_map(|home| self.usable_function(home, name));
        self.own_function(ty, name)
            .into_iter()
            .chain(found)
            .collect()
    }

    /// The function `name` that a module has, if code in this file can use it from there.
    pub(super) fn usable_function(&self, module: FileId, name: Symbol) -> Option<ItemId> {
        let program = self.context.program();
        let given = program.given(module, name)?;
        let is_usable =
            is_function(&given.item.kind) && given.is_for(self.item.file, program.modules);
        is_usable.then_some(given.item.id)
    }

    /// The function `name` in the module of its own of a type. That module can have the name of the
    /// type by chance, as `std/system/settings` for the `Settings` of a program, so the function has to
    /// be about the type.
    // [MOD-19]
    fn own_function(&self, ty: TyId, name: Symbol) -> Option<ItemId> {
        let Ty::Named(owner, _) = *self.unifier.get(ty) else {
            return None;
        };
        let is_about = |found: &ItemId| {
            let signature = (self.context.signatures)(*found);
            signature.is_some_and(|signature| signature.names(owner))
        };
        let mut own = self.own_modules(ty).into_iter();
        own.find_map(|module| self.usable_function(module, name).filter(is_about))
    }

    /// The function that turns a number of one type into another, when both are known types.
    pub(crate) fn conversion_advice(&self, found: TyId, want: TyId) -> Option<String> {
        let (Ty::Primitive(from), Ty::Primitive(to)) =
            (self.unifier.get(found), self.unifier.get(want))
        else {
            return None;
        };
        conversion(*from, &format!("to_{}", to.name()))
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
    pub(crate) fn implements(&mut self, ty: TyId, trait_name: &str) -> bool {
        let Some(of) = self.context.prelude_trait(trait_name) else {
            return false;
        };
        let before = self.unifier.variable_count();
        let mut search = Search::new(self.context, self.signature, &mut self.unifier);
        let found = search.find(ty, of);
        // Nobody asks for the types that the search tried out.
        self.unifier.discard_from(before);
        found.is_ok_and(|found| found != Evidence::Error)
    }

    /// The module with the functions of a type. Types that are built into the language have one in
    /// the standard library (MOD-19).
    pub(crate) fn home(&self, ty: TyId) -> Option<FileId> {
        match *self.unifier.get(ty) {
            Ty::Named(owner, _) => Some(owner.file),
            Ty::Primitive(primitive) => self.context.program().modules.find(primitive.module()?),
            Ty::Array(_) => self.context.program().modules.find(paths::ARRAY),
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

    /// The modules with the functions of a type: the one that declares it, and then the indexes that
    /// pass it on.
    // [EXP-39]
    pub(crate) fn homes(&self, ty: TyId) -> Vec<FileId> {
        if let Ty::Named(owner, _) = *self.unifier.get(ty) {
            return self.context.program().modules.homes(owner).collect();
        }
        self.home(ty).into_iter().collect()
    }

    /// The functions of a module that code in this file can use from there.
    pub(crate) fn functions_of_module(&self, module: FileId) -> Vec<ItemId> {
        let program = self.context.program();
        let given = program.all_given(module).into_iter();
        let functions = given.filter(|given| {
            is_function(&given.item.kind) && given.is_for(self.item.file, program.modules)
        });
        functions.map(|given| given.item.id).collect()
    }

    /// The modules of its own that a type of the standard library has for its functions, such as
    /// `std/core/option`. One module cannot have two functions `map`, for `Option` and for `Result`
    /// (MOD-41).
    pub(super) fn own_modules(&self, ty: TyId) -> Vec<FileId> {
        let Ty::Named(owner, _) = *self.unifier.get(ty) else {
            return Vec::new();
        };
        let modules = self.context.program().modules;
        let name = self.text(owner.name);
        modules.of_library_type(owner.file, &name).collect()
    }

    pub(crate) fn function_of_module(
        &self,
        module: FileId,
        name: Symbol,
    ) -> Option<&'program Item> {
        let given = self.context.program().given(module, name)?;
        Some(given.item).filter(|item| is_function(&item.kind))
    }
}

/// What to say about a conversion of a number, or about one under another name, such as `round_to_f64`
/// (TYP-46).
pub(super) fn conversion(from: Primitive, name: &str) -> Option<String> {
    let to = ["try_to_", "round_to_", "to_"]
        .into_iter()
        .find_map(|start| name.strip_prefix(start))?;
    let to = Primitive::named(to).filter(|to| to.is_number() && from.is_number())?;
    let always_fits = always_fits(from, to);
    let to = to.name();
    Some(if always_fits {
        format!("the conversion is `to_{to}()`")
    } else {
        format!(
            "the conversion is `to_{to}()`, which stops the program if the number does not fit; \
             `try_to_{to}()` gives `None` there"
        )
    })
}

/// Whether the conversion of a number to another type cannot stop the program (TYP-46).
pub(crate) fn always_fits(from: Primitive, to: Primitive) -> bool {
    match (from.integer_range(), to.integer_range()) {
        (_, None) => true,
        (Some(from), Some(to)) => to.start() <= from.start() && from.end() <= to.end(),
        (None, Some(_)) => false,
    }
}

pub(crate) fn is_function(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Function | ItemKind::ExternFunction(_))
}
