//! `for` through a stream, whose values are found with effects while the loop runs (EXP-60). The
//! loop closes the stream (EXP-61).

use std::mem;

use asterion_diag::Report;
use asterion_resolve::ExprId;
use asterion_span::NodeId;
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::code::effects::scopes::Performed;
use crate::found::{OpenCall, OpenKind, TypeAt};
use crate::types::mismatch::{Because, Want};
use crate::types::ty::{Ty, TyId};

/// A type of the library whose next value is found with effects, which `next` of `Iter` cannot have.
pub(crate) struct Source {
    module: &'static str,
    name: &'static str,
    /// The function of its module that gives the next value, or `None` at the end. Nobody else has
    /// to see it.
    next: &'static str,
    /// The function of its module that ends its use, with the same type parameters.
    close: &'static str,
}

const SOURCES: &[Source] = &[
    Source {
        module: "std/core/stream",
        name: "Stream",
        next: "read",
        close: "end",
    },
    Source {
        module: "std/async",
        name: "Channel",
        next: "receive",
        close: "close",
    },
];

/// The code after `in`, while it is checked.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Through {
    items: ExprId,
    /// Whether a `?` after it is that of the loop, and not of a call or a `Result`.
    is_marked: bool,
}

/// The `?` of a loop, after what it goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    /// There is one.
    Given,
    /// There is none.
    Missing,
    /// There is none, and one that takes the stream out of a `Result` is missing as well, about
    /// which there is a message already.
    Reported,
}

/// What a loop goes through.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Items {
    pub(crate) id: ExprId,
    pub(crate) ty: TyId,
    mark: Mark,
}

impl Checker<'_, '_> {
    /// The value that a loop goes through.
    pub(crate) fn items(&mut self, id: ExprId) -> Items {
        let own = Through {
            items: id,
            is_marked: false,
        };
        let around = self.found.through.replace(own);
        let found = self.expr(id, None);
        let own = mem::replace(&mut self.found.through, around);
        let ty = self.plain(id, found);
        let mark = match own {
            Some(own) if own.is_marked => Mark::Given,
            Some(_) | None if ty != found => Mark::Reported,
            Some(_) | None => Mark::Missing,
        };
        Items { id, ty, mark }
    }

    /// Whether the `?` of `id`, after a value of the type `ty`, is that of the loop which goes
    /// through it.
    // [EXP-60]
    pub(crate) fn is_question_of_loop(&mut self, id: ExprId, ty: TyId) -> bool {
        if !self
            .found
            .through
            .is_some_and(|through| through.items == id)
            || self.source_of(ty).is_none()
        {
            return false;
        }
        self.found.through = Some(Through {
            items: id,
            is_marked: true,
        });
        true
    }

    /// The source that values of a type are, if they are one.
    pub(crate) fn source_of(&self, ty: TyId) -> Option<&'static Source> {
        let Ty::Named(owner, _) = *self.unifier.get(ty) else {
            return None;
        };
        SOURCES
            .iter()
            .find(|source| self.context.module_type(source.module, source.name) == Some(owner))
    }

    /// The type of the values that the loop `id` asks a source for until there are no more.
    // [EXP-60], [EXP-61], [EFF-23]
    pub(crate) fn received(&mut self, id: ExprId, source: &Source, items: Items) -> TyId {
        let node = self.node(items.id);
        let [next, close] = [source.next, source.close].map(|name| {
            let Ty::Named(owner, _) = self.unifier.get(items.ty) else {
                return None;
            };
            let program = self.context.program();
            let given = program.given(owner.file, program.symbols.intern(name))?;
            Some(given.item.id)
        });
        let (Some(next), Some(close)) = (next, close) else {
            return self.fail_broken(node, "the module of a source does not have its functions");
        };
        let function = match self.function(id, next, node) {
            Ok(function) => function,
            Err(error) => return error,
        };
        if let Some(of) = function.parameters.first() {
            let because = Because::For;
            self.expect(items.ty, Want { ty: *of, because }, node);
        }
        self.found.closing.insert(id, close);
        self.found.rounds.push(TypeAt {
            id,
            ty: function.result,
        });
        let caught = self.check_question_of_loop(items, function.row);
        let performed = Performed {
            row: function.row,
            caught,
            name: None,
            operation: None,
            node,
            call: None,
        };
        self.perform_all(id, performed);
        // `Option[Item]`
        if let Ty::Named(_, found) = self.unifier.get(function.result)
            && let [item] = found[..]
        {
            return item;
        }
        self.fail_broken(node, "the next value of a source has another type")
    }

    /// Checks that there is a `?` after what a loop goes through if the next value can fail, and
    /// otherwise none. Returns the failures about which this says all.
    // [EXP-60]
    fn check_question_of_loop(&mut self, items: Items, row: TyId) -> Vec<TyId> {
        let Items { id, mark, .. } = items;
        let failures = self.failures_of(row);
        if self.unifier.effects(row).rest.is_some() && mark != Mark::Given {
            self.found.open_calls.push(OpenCall {
                id,
                row,
                name: None,
                failures: failures.clone(),
                kind: OpenKind::Stream,
            });
        }
        let place = self.place(self.node(id));
        match (failures.first(), mark) {
            (Some(effect), Mark::Missing) => {
                let error = self.error_of(*effect).unwrap_or(*effect);
                let message = format!(
                    "reading the next value can fail with `{}`, so this `for` needs a `?`",
                    self.writer().text(error)
                );
                let report = Report::new(SpecRule::EXP_60, place, message);
                let start = "write `?` after it to pass the failure on";
                let report = match self.question_hint(id, error, start) {
                    Some(hint) => report.hint(hint),
                    None => report.note(
                        "the code here may not fail: put the loop into `attempt { ... }` and look at \
                         its `Result`",
                    ),
                };
                self.report(report);
                failures
            }
            // An effect that could not be found can be the failure, and is reported already.
            (None, Mark::Given) if self.unifier.effects(row).error.is_some() => failures,
            (None, Mark::Given) => {
                let message = "the values of this stream come without failures, so there is nothing \
                               for `?` to pass on";
                let report = Report::new(SpecRule::EXP_60, place, message);
                self.report(report.note("leave out `?`"));
                failures
            }
            (Some(_), Mark::Reported) => failures,
            (Some(_), Mark::Given) | (None, Mark::Missing | Mark::Reported) => Vec::new(),
        }
    }

    /// Reports a loop whose stream turned out to fail with `late` only through code after it.
    // [EXP-60]
    pub(super) fn report_late_failure_of_loop(&mut self, items: ExprId, late: TyId) {
        let error = self.error_of(late).unwrap_or(late);
        let message = format!(
            "reading the next value can fail with `{}`, but only code after this loop says so",
            self.writer().text(error)
        );
        let mut report = Report::new(SpecRule::EXP_60, self.place(self.node(items)), message);
        if let Some(ty) = self.found.type_of(items) {
            report = report.note(format!(
                "write the type of the stream where it is made, as in `let values: {} = ...`, and \
                 `?` after it here",
                self.writer().text(ty)
            ));
        }
        self.report(report);
    }

    /// Reports a value outside of functions that is a stream or has one in its type: it would change
    /// for the whole program.
    // [PRG-04]
    pub(crate) fn check_no_stream_outside(&mut self, ty: TyId, node: NodeId) {
        let mut left = vec![ty];
        while let Some(part) = left.pop() {
            if self.source_of(part).is_none() {
                left.extend(self.unifier.get(part).parts());
                continue;
            }
            let message = "a stream cannot be a value outside of functions, because each value that \
                           is read is gone for the whole program";
            let report = Report::new(SpecRule::PRG_04, self.place(node), message);
            self.report(report.note(
                "write a function that gives a new one, as in `fn numbers() -> Stream[i32, ()]`",
            ));
            return;
        }
    }

    /// What to write if a `?` follows a stream that can fail at another place than after `in`.
    pub(crate) fn advice_for_stream(&mut self, ty: TyId) -> Option<&'static str> {
        self.source_of(ty)?;
        let Ty::Named(_, arguments) = self.unifier.get(ty) else {
            return None;
        };
        let row = *arguments.last()?;
        if self.failures_of(row).is_empty() {
            return None;
        }
        Some(
            "leave out `?`: a stream says what goes wrong when its values are read, so the `?` is \
             written there, as in `for value in stream? { ... }`",
        )
    }
}
