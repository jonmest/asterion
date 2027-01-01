//! What a `?` needs (EFF-18), and what is said about one that is missing, too much, or in a function
//! that does not say that it can fail.

use asterion_diag::{Edge, Edit, Fix, Hint, Report};
use asterion_resolve::{Expr, ExprId, Primitive, TypeDefinition};
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checked::Creator;
use crate::checker::Checker;
use crate::code::calls::{Call, Callable};
use crate::code::constructors::{self, Content};
use crate::code::effects::scopes::{Limit, Scope};
use crate::types::ty::{Ty, TyId};
use crate::types::unify::Comparison;

/// What a failure needs to go on from here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WayOut {
    /// Nothing: the code around can fail with it.
    Open,
    /// The function has to say that it can fail, with this effect.
    Closed(TyId),
    /// The function fails with another error, which this call at the end makes of it.
    Other(String),
    /// It cannot, because the code may not fail.
    Nowhere,
}

impl Checker<'_, '_> {
    /// How to pass a failure with `error` on from the code `of`: a `?` after it, and what the
    /// function around it needs for that. `None` if the code here may not fail.
    pub(crate) fn question_hint(&mut self, of: ExprId, error: TyId, start: &str) -> Option<Hint> {
        // After `f(_, a)`, it would be about the function that this makes (EXP-11).
        if self.gap_note(self.node(of)).is_some() {
            return Some(Hint {
                message: "write a closure with a `?`, as in `fn(value) f(value, 1)?`".to_owned(),
                edits: Vec::new(),
            });
        }
        let way = self.way_out(error);
        let text = match &way {
            WayOut::Other(change) => format!("{change}?"),
            WayOut::Open | WayOut::Closed(_) | WayOut::Nowhere => "?".to_owned(),
        };
        let message = match &way {
            WayOut::Open => start.to_owned(),
            WayOut::Closed(_) => format!("{start}, and {}", self.say_failure(error)),
            WayOut::Other(change) => {
                format!("{start} as the error of this function: `{change}?`")
            }
            WayOut::Nowhere => return None,
        };
        // An effect cannot be written while its error is not known.
        if matches!(way, WayOut::Closed(_)) && self.is_undecided(error) {
            let message = format!(
                "{start}, and say in the type of `{}` with what it fails",
                self.text(self.item.name)
            );
            let edits = Vec::new();
            return Some(Hint { message, edits });
        }
        let question = Edit::Insert {
            location: self.place(self.node(of)),
            side: Edge::After,
            text,
        };
        let mut fix = Fix::new(message, question);
        if let WayOut::Closed(effect) = way {
            let effects = vec![self.writer().text(effect)];
            fix = self.with_imports(fix, &[effect]).and(Edit::Effects {
                function: self.context.name_of(self.item),
                effects,
            });
        }
        Some(Hint {
            message: fix.title,
            edits: fix.edits,
        })
    }

    pub(crate) fn way_out(&mut self, error: TyId) -> WayOut {
        for index in (0..self.scopes.len()).rev() {
            let (row, limit) = match self.scopes.get(index) {
                Some(Scope::Handler {
                    handled,
                    is_clause: true,
                    ..
                }) => {
                    let own = handled.first().and_then(|handled| handled.version);
                    let Some(own) = own.and_then(|own| self.error_of(own)) else {
                        return WayOut::Nowhere;
                    };
                    return if self.unifier.compare(error, own) == Comparison::Different {
                        WayOut::Other(self.change_of_error(error, own))
                    } else {
                        WayOut::Open
                    };
                }
                Some(Scope::Handler {
                    handled,
                    is_deferred: false,
                    ..
                }) => {
                    let mut handled = handled.iter();
                    if handled.any(|handled| self.context.fail() == Some(handled.effect)) {
                        return WayOut::Open;
                    }
                    continue;
                }
                Some(Scope::Function { row, limit, .. }) => (*row, *limit),
                // The code of a `defer` cannot fail (EXP-36).
                Some(Scope::Handler {
                    is_deferred: true, ..
                })
                | None => return WayOut::Nowhere,
            };
            let effects = self.unifier.effects(row);
            let errors = effects
                .known
                .iter()
                .filter_map(|effect| self.error_of(*effect));
            let errors: Vec<_> = errors.collect();
            let mut fitting = errors.iter();
            let is_open = effects.rest.is_some()
                || effects.error.is_some()
                || fitting
                    .any(|other| self.unifier.compare(error, *other) != Comparison::Different);
            return match (is_open, limit, &errors[..]) {
                (true, _, _) => WayOut::Open,
                (false, Limit::Signature, &[only]) => {
                    WayOut::Other(self.change_of_error(error, only))
                }
                (false, Limit::Signature, _) => match self.context.fail() {
                    Some(fail) => WayOut::Closed(self.failure(fail, error)),
                    None => WayOut::Nowhere,
                },
                (false, _, _) => WayOut::Nowhere,
            };
        }
        WayOut::Nowhere
    }

    /// What to write so that the function around the code says that it can fail with `error`.
    fn say_failure(&self, error: TyId) -> String {
        let error = self.writer().text(error);
        let function = self.text(self.item.name);
        let declared = self.found.row.map(|row| self.writer().effects(row));
        if declared.is_none_or(|declared| declared.is_empty()) {
            format!("write `does Fail[{error}]` after the type of the result of `{function}`")
        } else {
            format!("add `Fail[{error}]` to the effects of `{function}`")
        }
    }

    /// The call that makes an error of the type `to` out of one of the type `from`:
    /// `.map_err(NotAnAmount)` if a variant is for that.
    pub(crate) fn change_of_error(&mut self, from: TyId, to: TyId) -> String {
        match self.variant_with(from, to) {
            Some(variant) => format!(".map_err({variant})"),
            None => ".map_err(fn(error) ...)".to_owned(),
        }
    }

    /// The one variant of the type `to` that holds a value of the type `from` and nothing else.
    fn variant_with(&mut self, from: TyId, to: TyId) -> Option<String> {
        let Ty::Named(item, arguments) = self.unifier.get(to).clone() else {
            return None;
        };
        let TypeDefinition::Sum(variants) = self.context.declared(item)?.definition else {
            return None;
        };
        let mut fitting = Vec::new();
        for variant in variants {
            let creator = Creator {
                item,
                variant: Some(variant.name),
            };
            let types = &mut self.unifier.types;
            let content = constructors::content(creator, &arguments, self.context, types);
            if let Some(Content::Positional(parts)) = content
                && let [part] = parts[..]
                && self.unifier.compare(part, from) == Comparison::Equal
            {
                fitting.push(variant.name);
            }
        }
        let &[only] = &fitting[..] else { return None };
        Some(self.text(only))
    }

    /// Reports a `?` after the value of a call or of other code that is no `Result`.
    // [EFF-18]
    pub(crate) fn question_after(&mut self, value: ExprId, ty: TyId, node: NodeId) -> TyId {
        if matches!(
            self.unifier.get(ty),
            Ty::Error(_) | Ty::Primitive(Primitive::Never)
        ) {
            return ty;
        }
        if self.is_undecided(ty) {
            return self.needs_type(SpecRule::EFF_18, node, ty, " before `?`");
        }
        let text = self.writer().text(ty);
        let is_option = matches!(
            self.unifier.get(ty),
            Ty::Named(item, _) if Some(*item) == self.context.option()
        );
        let is_call = self.is_call(value) && !self.is_constructor(value);
        let message = if is_call && !is_option {
            format!(
                "`{}` cannot fail, so it needs no `?`",
                self.called_text(value)
            )
        } else {
            format!("`?` needs a `Result`, but this is `{text}`")
        };
        let advice = if let Some(advice) = self.advice_for_stream(ty) {
            advice
        } else if is_option {
            "write `.ok_or(error)?`, which fails with `error` if there is no value"
        } else if is_call {
            "leave out `?`"
        } else {
            "leave out `?`, which is only for a call that can fail and for a `Result`"
        };
        let mut report = Report::new(SpecRule::EFF_18, self.place(node), message).note(advice);
        if is_option && self.gives_option() {
            report = report
                .note("to give `None` as well, write `let Some(value) = ... else { return None }`");
        }
        let error = self.report(report);
        self.poison(error)
    }

    /// Whether the code belongs to a function that gives an `Option`, and not to a closure in one.
    fn gives_option(&self) -> bool {
        let [want] = &self.results[..] else {
            return false;
        };
        matches!(self.unifier.get(want.ty), Ty::Named(item, _) if Some(*item) == self.context.option())
    }

    pub(crate) fn is_constructor(&self, id: ExprId) -> bool {
        matches!(self.body.expressions[id].content, Expr::Call { function, .. }
            if matches!(self.body.expressions[function].content, Expr::Constructor(_)))
    }

    /// Reports the `?` after the call `id` where its `Result` is needed, as in
    /// `kept(save(order)?)` for a function that takes the `Result`.
    pub(crate) fn report_question_too_much(&mut self, id: ExprId) -> TyId {
        let called = self.called_text(id);
        if let Some(several) = self.found.several.get(&id).copied() {
            return self.report_question_of_several(id, several);
        }
        let message = format!(
            "the code around this takes the whole `Result` of `{called}`, but `?` takes only the \
             value out of it"
        );
        let report = Report::new(SpecRule::EFF_18, self.place(self.node(id)), message);
        let error = self.report(report.note("leave out `?`"));
        self.poison(error)
    }

    /// Reports a `?` after a call that never gives a value, such as `Fail.raise(error)`.
    pub(crate) fn report_question_after_stop(&mut self, id: ExprId) {
        let called = self.called_text(id);
        let message =
            format!("`{called}` always fails and never gives a value, so it needs no `?`");
        let report = Report::new(SpecRule::EFF_18, self.place(self.node(id)), message);
        self.report(report.note("leave out `?`"));
    }

    /// Reports a call without a `?` whose function can fail in two ways.
    // [EFF-19]
    pub(crate) fn report_two_failures(
        &mut self,
        call: &Call<'_>,
        given: TyId,
        failures: [TyId; 2],
    ) -> TyId {
        let id = call.id;
        let called = self.called_text(id);
        let is_wanted = self.wanted_of(call, &failures).is_some();
        let is_kept = is_wanted && self.has_written_type(id);
        let [first, second] = failures.map(|effect| self.error_of(effect).unwrap_or(effect));
        let (one, other) = self.writer().both(first, second);
        let message = format!(
            "`{called}` can fail with `{one}` and with `{other}`, and a `Result` has one error"
        );
        let place = self.place(self.node(id));
        let hint = Hint {
            message: if is_kept {
                format!(
                    "write `?` after it: `{one}` stays in the `Result`, and `{other}` is passed on"
                )
            } else {
                "write `?` after it to pass both on".to_owned()
            },
            edits: vec![Edit::Insert {
                location: place,
                side: Edge::After,
                text: "?".to_owned(),
            }],
        };
        let mut report = Report::new(SpecRule::EFF_19, place, message);
        // With only a `?`, the `Result` that is needed would be missing.
        if is_kept || !is_wanted {
            report = report.hint(hint);
        }
        if !is_kept {
            report = report.note(self.advice_for_one(id, given, &one));
        }
        let error = self.report(report);
        self.poison(error)
    }

    /// Checks that the call of a `with` has a `?` if its function says itself that it can fail,
    /// and otherwise none.
    // [EXP-51]
    pub(crate) fn check_question_of_with(
        &mut self,
        id: ExprId,
        callable: &Callable,
        fails: Option<TyId>,
    ) {
        let is_marked = self.found.marked.contains(&id);
        let called = self.called_text(id);
        let place = self.place(self.node(id));
        match fails {
            Some(effect) if !is_marked => {
                let can = self.can(effect, callable.name);
                let message = format!("{can}, so this `with` needs a `?`");
                let hint = Hint {
                    message: format!("write `with {}?`", self.call_text(id)),
                    edits: vec![Edit::Insert {
                        location: place,
                        side: Edge::After,
                        text: "?".to_owned(),
                    }],
                };
                self.report(Report::new(SpecRule::EXP_51, place, message).hint(hint));
            }
            None if is_marked => {
                let message = format!("`{called}` itself cannot fail, so this `with` needs no `?`");
                let advice = "leave out `?`: the code after the `with` already passes its failures \
                              on, with a `?` of its own";
                self.report(Report::new(SpecRule::EXP_51, place, message).note(advice));
            }
            Some(_) | None => {}
        }
    }
}
