//! What was probably meant by code whose type is not the one that is needed.

use asterion_diag::Report;
use asterion_resolve::{Constructor, Expr, ItemKind, Literal, Primitive};
use asterion_span::NodeId;
use asterion_spec::library::names;

use crate::checker::Checker;
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::VariableKind;

/// Text with values in it is not a query, because they would become a part of the SQL (PRG-215).
const HOW_TO_WRITE_A_QUERY: &str = "write `sql` before the text, as in `sql\"select name from \
                                    notes where id = ${id}\"`; then a value in `${}` is sent apart \
                                    from the statement and cannot change what it does";

impl Checker<'_, '_> {
    /// Says that numbers are not converted on their own, and which function converts.
    pub(super) fn number_advice(
        &self,
        report: Report,
        found: TyId,
        want: TyId,
        node: NodeId,
    ) -> Report {
        if let Some(number) = self.number_before_dots(node)
            && let Ty::Primitive(to) = self.unifier.get(want)
            && to.integer_range().is_some()
        {
            let found = self.writer().text(found);
            let to = to.name();
            return report.note(format!(
                "`{number}` is an `{found}` here: for `{to}`, write `{number}{to}`"
            ));
        }
        let report = report.note("numbers are never converted automatically");
        match self.conversion_advice(found, want) {
            Some(advice) => report.note(advice),
            None => report,
        }
    }

    /// The same for the numbers that a loop goes through, where the call would be in its block.
    pub(super) fn advice_for_items(
        &self,
        report: Report,
        found: TyId,
        want: TyId,
        node: NodeId,
    ) -> Report {
        if !self.is_number(want) || !self.is_number(found) {
            return report;
        }
        self.where_fixed(report, found, node).note(
            "numbers are never converted automatically: write the type that they have, and convert \
             each one in the loop",
        )
    }

    /// The number without a suffix that a call such as `1.shift_left(3)` starts with.
    fn number_before_dots(&self, node: NodeId) -> Option<u64> {
        let mut expressions = self.body.expressions.iter();
        let (_, call) = expressions.find(|(_, expr)| {
            expr.node == node && matches!(expr.content, Expr::MethodCall { .. })
        })?;
        let mut content = &call.content;
        while let Expr::MethodCall { receiver, .. } = content {
            content = &self.body.expressions[*receiver].content;
        }
        let Expr::Literal(Literal::Integer {
            value,
            suffix: None,
        }) = content
        else {
            return None;
        };
        Some(*value)
    }

    /// What was probably meant by the code at `node`.
    pub(super) fn advice(&mut self, want: Want, found: TyId, node: NodeId) -> Option<String> {
        let advice = self.advice_for_types(want.ty, found, node);
        advice.or_else(|| self.advice_for_whole_value(found, want))
    }

    fn advice_for_types(&mut self, want: TyId, found: TyId, node: NodeId) -> Option<String> {
        if let Some(advice) = self.advice_for_made_result(want, node) {
            return Some(advice.to_owned());
        }
        if self.unifier.is(want, Primitive::Unit)
            && let Some(advice) = self.advice_for_lost_change(found, node)
        {
            return Some(advice);
        }
        // Code that has no value, such as that of a `defer`, has no use for the value inside.
        if self.wraps(found, want)
            && !self.unifier.is(want, Primitive::Unit)
            && let Some(advice) = self.advice_for_wrapped(found)
        {
            return Some(advice);
        }
        if let Some(advice) = self.advice_for_literal(want, found, node) {
            return Some(advice.to_owned());
        }
        if let Some(advice) = self.text_advice(found, want) {
            return Some(advice);
        }
        if let Some(advice) = self.texts_advice(found, want) {
            return Some(advice);
        }
        if let Some(advice) = self.bound_for_number(want, node) {
            return Some(advice);
        }
        if let Some(advice) = self.advice_for_array(want, found) {
            return Some(advice.to_owned());
        }
        let same =
            |left: TyId, right: TyId| self.unifier.resolve(left) == self.unifier.resolve(right);
        if let Some(advice) = self.advice_for_kept(want, found) {
            return Some(advice);
        }
        if let Ty::Function(function) = self.unifier.get(found)
            && same(function.result, want)
        {
            return Some("this is a function; add `(...)` to call it".to_owned());
        }
        if let (Ty::Named(item, _), Ty::Function(_)) =
            (self.unifier.get(found), self.unifier.get(want))
            && self.context.module_type(names::FIELD) == Some(*item)
        {
            let advice = "this is a field and not a function: write `field.get(_)`";
            return Some(advice.to_owned());
        }
        if let Ty::Function(function) = self.unifier.get(want)
            && let [_] = function.parameters[..]
            && same(function.result, found)
        {
            let advice = "this is a value and not a function: write `fn(_)` before it for a \
                          function that always gives this value";
            return Some(advice.to_owned());
        }
        let advice = self.wrap_advice(want, found);
        advice.or_else(|| self.advice_for_more_effects(want, found, node))
    }

    /// How a function promises not to keep an argument, if that is all that is missing.
    fn advice_for_kept(&self, want: TyId, found: TyId) -> Option<String> {
        let (Ty::Function(function), Ty::Function(wanted)) =
            (self.unifier.get(found), self.unifier.get(want))
        else {
            return None;
        };
        if function.local.len() != wanted.local.len()
            || function.parameters.len() != wanted.parameters.len()
        {
            return None;
        }
        let mut modes = function.local.iter().zip(&wanted.local);
        let place = modes.position(|(own, wanted)| !own && *wanted)?;
        let is_code = matches!(
            self.unifier.get(*wanted.parameters.get(place)?),
            Ty::Function(_)
        );
        let how = if is_code {
            "write the type of its parameter without `kept`, as in `fn(body: fn() -> i32) ...`"
        } else {
            "write `local` before the type of its parameter"
        };
        Some(format!(
            "this function may keep its argument, but the argument is `local` here: {how}"
        ))
    }

    /// The function beside the called one that takes bytes or a text whole, where this one takes code that writes them:
    /// `write_bytes` beside `write`.
    fn advice_for_whole_value(&self, found: TyId, want: Want) -> Option<String> {
        let (Ty::Function(_), Because::Argument { callee, .. }) =
            (self.unifier.get(want.ty), want.because)
        else {
            return None;
        };
        let kind = if self.unifier.is(found, Primitive::String) {
            "text"
        } else if let Ty::Array(element) = *self.unifier.get(found)
            && self.unifier.is(element, Primitive::U8)
        {
            "bytes"
        } else {
            return None;
        };
        let (callee, program) = (callee?, self.context.program());
        let name = format!("{}_{kind}", self.text(callee.name));
        let beside = (program.trees)(callee.file).named(program.symbols.intern(&name))?;
        matches!(beside.kind, ItemKind::Function)
            .then(|| format!("write `{name}` to pass the {kind} directly"))
    }

    /// How something that is no array becomes one: a range and the other collections, and the bytes of a text.
    fn advice_for_array(&self, want: TyId, found: TyId) -> Option<&'static str> {
        let Ty::Array(element) = *self.unifier.get(want) else {
            return None;
        };
        if self.unifier.is(found, Primitive::String) {
            let are_bytes = self.unifier.is(element, Primitive::U8);
            return are_bytes.then_some("for its bytes, write `text.to_bytes()`");
        }
        let Ty::Named(item, _) = self.unifier.get(found) else {
            return None;
        };
        let collections = [
            "List",
            "Map",
            "Queue",
            "Range",
            "Set",
            "SortedMap",
            "SortedSet",
        ];
        let is_collection = collections.contains(&self.text(item.name).as_str());
        is_collection.then_some("for an array of its values, write `value.to_array()`")
    }

    /// How a function gives a value that fits code with more effects, where the type of the value names only some of
    /// them: `Route[Desk]` is no `Route[(Desk, Http)]`, and a stream of files none of files and a database (EFF-07).
    fn advice_for_more_effects(&self, want: TyId, found: TyId, node: NodeId) -> Option<String> {
        let fewer = self.fewer_effects(want, found)?;
        let (text, row) = (self.writer().text(found), self.writer().text(fewer));
        let more = match row.strip_suffix(')') {
            Some(row) if row.starts_with('(') => format!("{row}, E)"),
            _ => format!("({row}, E)"),
        };
        let text = text.replacen(&format!("{row}]"), &format!("{more}]"), 1);
        Some(match self.called_function(node) {
            Some(name) => format!(
                "declare it as `fn {name}[E](...) -> {text}`, so that its result can be used with \
                 more effects"
            ),
            None => format!(
                "declare the function that it comes from with a type parameter for more effects, \
                 as in `fn f[E](...) -> {text}`"
            ),
        })
    }

    /// The name of the function that `node` calls, if it is a call of a declared one.
    fn called_function(&self, node: NodeId) -> Option<String> {
        let mut expressions = self.body.expressions.iter();
        let (_, call) = expressions
            .find(|(_, expr)| expr.node == node && matches!(expr.content, Expr::Call { .. }))?;
        let Expr::Call { function, .. } = call.content else {
            return None;
        };
        let Expr::Function(function) = self.body.expressions[function].content else {
            return None;
        };
        Some(self.text(function.name))
    }

    /// The effects in `found` that are only a part of those in `want`, if the types are the same otherwise.
    fn fewer_effects(&self, want: TyId, found: TyId) -> Option<TyId> {
        let types = (self.unifier.get(want), self.unifier.get(found));
        if let (Ty::Array(want), Ty::Array(found)) = types {
            return self.fewer_effects(*want, *found);
        }
        if let (Ty::Named(item, want), Ty::Named(of, found)) = types
            && item == of
        {
            let mut parts = want.iter().zip(found);
            return parts.find_map(|(want, found)| self.fewer_effects(*want, *found));
        }
        let (Ty::Row(_), Ty::Row(_)) = types else {
            return None;
        };
        // As text, because an effect such as `Fail[_]` can be known by now without being the same entry.
        let resolved = |ty: TyId| -> Vec<String> {
            let known = self.unifier.effects(ty).known.into_iter();
            known.map(|ty| self.writer().text(ty)).collect()
        };
        let (want, own) = (resolved(want), resolved(found));
        let is_part = !own.is_empty() && own.iter().all(|effect| want.contains(effect));
        (is_part && own.len() < want.len()).then_some(found)
    }

    /// The constructor for a value of the type `found`, where an `Option` or a `Result` of one is needed.
    fn wrap_advice(&self, want: TyId, found: TyId) -> Option<String> {
        let Ty::Named(item, arguments) = self.unifier.get(want) else {
            return None;
        };
        let inside = *arguments.first()?;
        let is_open_number = self.unifier.kind(found).is_some() && self.is_number(found);
        let fits = self.unifier.resolve(inside) == self.unifier.resolve(found)
            || is_open_number && self.is_number(inside);
        let wrap = match self.text(item.name).as_str() {
            "Option" if fits => "Some",
            "Result" if fits => "Ok",
            _ => return None,
        };
        Some(format!("write `{wrap}(...)` around it"))
    }

    /// What to write for a call such as `items.push(1)` at the end of a block that has no value.
    // [EXP-45]
    fn advice_for_lost_change(&self, found: TyId, node: NodeId) -> Option<String> {
        let expressions = self.body.expressions.iter();
        expressions
            .filter(|(_, expr)| expr.node == node)
            .find_map(|(value, _)| self.change_advice(value, found))
    }

    /// How to write a text or a query, where a character or a text stands in its place.
    fn advice_for_literal(
        &mut self,
        want: TyId,
        found: TyId,
        node: NodeId,
    ) -> Option<&'static str> {
        if self.is_character(node) && self.unifier.is(want, Primitive::String) {
            return Some("write a text with `\"`, also if it has one character, as in `\"a\"`");
        }
        if self.unifier.is(want, Primitive::Char) && self.is_text_of_one_character(node) {
            return Some("write a character with `'`, as in `'a'`");
        }
        if self.unifier.is(found, Primitive::String)
            && let Ty::Named(item, _) = *self.unifier.get(want)
            && self.context.module_type(names::QUERY) == Some(item)
        {
            return Some(HOW_TO_WRITE_A_QUERY);
        }
        None
    }

    /// How to turn the elements of an array into texts where an array of texts is needed, as in
    /// `[1, 2].join(", ")`.
    fn texts_advice(&mut self, found: TyId, want: TyId) -> Option<String> {
        let (Ty::Array(found), Ty::Array(want)) = (self.unifier.get(found), self.unifier.get(want))
        else {
            return None;
        };
        let (found, want) = (self.unifier.resolve(*found), *want);
        if !self.unifier.is(want, Primitive::String) {
            return None;
        }
        // A number that is not decided yet is `i32` or `f64`, and both have `Display`.
        let is_number = self
            .unifier
            .kind(found)
            .is_some_and(|kind| kind != VariableKind::Any);
        let text = if is_number || self.implements(found, "Display") {
            "\"${item}\""
        } else if self.implements(found, "Debug") {
            "item.debug()"
        } else {
            return None;
        };
        Some(format!(
            "to make a text of each element, write `items.map(fn(item) {text})`"
        ))
    }

    /// What to write in place of `Ok(...)` and `Err(...)` where no `Result` is needed: a function
    /// that can fail gives the value itself (EFF-40).
    fn advice_for_made_result(&self, want: TyId, node: NodeId) -> Option<&'static str> {
        let is_result = |ty| matches!(self.unifier.get(ty), Ty::Named(item, _) if Some(*item) == self.context.result());
        let mut expressions = self.body.expressions.iter();
        let (_, made) = expressions
            .find(|(_, expr)| expr.node == node && matches!(expr.content, Expr::Call { .. }))?;
        let Expr::Call { function, .. } = made.content else {
            return None;
        };
        let Expr::Constructor(
            Constructor::Unqualified { name, .. } | Constructor::Variant { name, .. },
        ) = self.body.expressions[function].content
        else {
            return None;
        };
        if is_result(want) {
            return None;
        }
        match self.text(name).as_str() {
            "Ok" => Some("leave out `Ok(...)`: a function that can fail gives the value itself"),
            "Err" => Some("write `Fail.raise(...)` instead of `Err(...)` to fail"),
            _ => None,
        }
    }

    /// How to ask something about a value of the type `ty`, which stands where a `Bool` is needed.
    pub(super) fn advice_for_condition(&self, ty: TyId) -> &'static str {
        let name = if let Ty::Named(item, _) = self.unifier.get(ty) {
            self.text(item.name)
        } else {
            String::new()
        };
        let has_elements = matches!(self.unifier.get(ty), Ty::Array(_))
            || self.unifier.is(ty, Primitive::String)
            || ["Map", "Set", "SortedMap", "SortedSet", "List", "Queue"].contains(&name.as_str());
        if name == "Option" {
            "write `value.is_some()` to ask whether there is a value, or `if let Some(value) = \
             ...` to use it as well"
        } else if name == "Result" {
            "write `value.is_ok()` to ask whether it worked, or `if let Ok(value) = ...` to use \
             the value as well"
        } else if has_elements {
            "write `!value.is_empty()` to ask whether something is in it"
        } else {
            "write a comparison, as in `value == 1`"
        }
    }

    /// How to get the value out of an `Option` or a `Result`, which is what the type `ty` is.
    pub(crate) fn advice_for_wrapped(&self, ty: TyId) -> Option<String> {
        let Ty::Named(item, _) = self.unifier.get(ty) else {
            return None;
        };
        let advice = match self.text(item.name).as_str() {
            "Option" => {
                "the value may be missing: write `.unwrap_or(...)` with what to use then, or a \
                 `match` for both cases"
            }
            "Result" => {
                "this may be an error: write `?` after it to get the value or pass the failure on, \
                 or a `match` for both cases"
            }
            _ => return None,
        };
        Some(advice.to_owned())
    }

    fn is_character(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| {
            expr.node == node && matches!(expr.content, Expr::Literal(Literal::Char(_)))
        })
    }

    fn is_text_of_one_character(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| {
            expr.node == node
                && matches!(expr.content, Expr::Literal(Literal::String(text))
                    if self.text(text).chars().count() == 1)
        })
    }

    /// The bound that lets a number in the code have the type of a type parameter (TYP-85).
    fn bound_for_number(&self, want: TyId, node: NodeId) -> Option<String> {
        let Ty::Param(_) = self.unifier.get(want) else {
            return None;
        };
        let mut expressions = self.body.expressions.iter();
        let (_, number) = expressions.find(|(_, expr)| expr.node == node)?;
        let Expr::Literal(literal) = number.content else {
            return None;
        };
        let bound = match literal {
            Literal::Integer { suffix: None, .. } => "Numeric",
            Literal::Float { suffix: None, .. } => "Float",
            Literal::Integer { .. }
            | Literal::Float { .. }
            | Literal::Char(_)
            | Literal::String(_)
            | Literal::Bool(_) => return None,
        };
        let name = self.writer().text(want);
        Some(format!(
            "`{name}` can be any type: write `{name}: {bound}` where it is declared, so that a \
             number such as this one can be a `{name}`"
        ))
    }

    /// Whether `ty` is an `Option` or a `Result` with a value of the type `inside`.
    fn wraps(&self, ty: TyId, inside: TyId) -> bool {
        matches!(self.unifier.get(ty), Ty::Named(_, arguments)
        if arguments.first().is_some_and(|first| {
            self.unifier.resolve(*first) == self.unifier.resolve(inside)
        }))
    }
}
