//! What a call of a function of the program does with its arguments, and what is known after it (TYP-65).

use std::mem;

use asterion_span::ItemId;

use crate::warnings::outside::found::{Carried, Doubted, Reach, Returned, Summary, Through, Way};
use crate::warnings::outside::possible::{Condition, Facts, Known, NumberId, Numbers, Seen};
use crate::warnings::outside::taint::{Doubt, Path, Root, Step, Taint};
use crate::warnings::outside::walk::calls::Call;
use crate::warnings::outside::walk::follow::{Exit, Walk};

impl Walk<'_, '_> {
    /// Notes what the function gives back, and what is known about its parameters after it.
    pub(super) fn summarize(&mut self) {
        let mut condition = Condition {
            yes: Facts::ended(),
            no: Facts::ended(),
        };
        let exits = mem::take(&mut self.exits);
        for Exit { value, facts } in &exits {
            let known = value.known();
            condition.yes = condition.yes.or(&facts.clone().and(&known.yes));
            condition.no = condition.no.or(&facts.clone().and(&known.no));
            self.found.summary.is_judged |= value.condition.is_some();
            if let Some(returned) = self.returned(value, facts) {
                self.found.summary.returned.push(returned);
            }
        }
        self.found.summary.yes = self.carried_from(&condition.yes);
        self.found.summary.no = self.carried_from(&condition.no);
        let doubted: Vec<_> = self.origins.doubted().collect();
        for (origin, doubt) in doubted {
            if let Some((Root::Parameter(parameter), path)) = self.origins.path(origin) {
                self.found.summary.doubted.push(Doubted {
                    parameter,
                    path,
                    doubt,
                });
            }
        }
    }

    /// What one end of the function gives back. `None` if that says nothing.
    fn returned(&self, value: &Taint, facts: &Facts) -> Option<Returned> {
        let is_compared = self.origins.is_compared(value);
        let roots = self.origins.roots(value);
        if value.numbers.is_empty() {
            let is_open = !roots.is_empty() && !is_compared;
            return is_open.then_some(Returned {
                roots,
                is_compared,
                number: None,
            });
        }
        let seen = Seen {
            facts,
            origins: &self.origins,
            unknown_from: Doubt::Numbers,
        };
        let known = value.numbers.iter().map(|number| Known {
            // A number that nobody can say anything about is none that makes something panic.
            numbers: self
                .values
                .numbers(*number, seen)
                .unwrap_or_else(Numbers::none),
            limit: self.values.limit_there(*number, seen),
        });
        let known = known.reduce(|one, other| Known {
            numbers: one.numbers.or(&other.numbers),
            limit: one.limit.or(other.limit),
        });
        Some(Returned {
            roots,
            is_compared,
            number: known,
        })
    }

    /// What is known about the parameters, and about what was taken from them.
    fn carried_from(&self, facts: &Facts) -> Option<Vec<Carried>> {
        if facts.is_ended() {
            return None;
        }
        let seen = Seen {
            facts,
            ..self.seen()
        };
        let numbers = facts.iter().map(|(number, _)| number);
        let carried = numbers.filter_map(|number| self.carried(number, seen));
        Some(carried.collect())
    }

    /// A number that was read from a parameter, for the place of the call.
    pub(super) fn carried(&self, number: NumberId, seen: Seen<'_>) -> Option<Carried> {
        let origin = self.values.origin(number)?;
        let (Root::Parameter(parameter), path) = self.origins.path(origin)? else {
            return None;
        };
        Some(Carried {
            parameter,
            path,
            of_type: self.values.of_type(number),
            known: Known {
                numbers: self
                    .values
                    .numbers(number, seen)
                    .unwrap_or_else(Numbers::all),
                limit: self.values.limit(number, seen),
            },
        })
    }

    /// A call of a function of the program, with what its summary says.
    pub(super) fn own(&mut self, item: ItemId, call: &Call<'_>) -> Taint {
        let known = self.known;
        let Some(summary) = known.summaries.get(&item) else {
            self.leave_arguments_in_doubt(call);
            return Taint::default();
        };
        for reach in &summary.reaches {
            self.reached(item, reach, call);
        }
        for given in &summary.given {
            self.meet_operation(given.asked, Way::In, &call.taint(given.parameter));
        }
        let is_question = self.is_bool(call.id);
        let can_fail = self.code.checked.caught.get(&call.id).is_some();
        if is_question && !summary.is_judged {
            self.leave_arguments_in_doubt(call);
        }
        if is_question || can_fail || self.is_wrapper(call.id) {
            for doubted in &summary.doubted {
                let part = self.part(call, doubted.parameter, &doubted.path);
                self.origins.leave_all_in_doubt(&part, doubted.doubt);
            }
        }
        let result = self.result(item, summary, call);
        let yes = self.known_here(summary.yes.as_deref(), call);
        let no = self.known_here(summary.no.as_deref(), call);
        let condition = Condition { yes, no };
        self.note(&condition);
        if can_fail {
            // Only without a failure did the function get to its end.
            let yes = condition.yes.or(&condition.no);
            let no = Facts::default();
            return result.with_condition(Condition { yes, no });
        }
        let after = condition.yes.clone().or(&condition.no);
        self.facts = mem::take(&mut self.facts).and(&after);
        if summary.is_judged {
            result.with_condition(condition)
        } else {
            result
        }
    }

    /// A parameter of the function that is called reaches an operation in it that can panic.
    fn reached(&mut self, item: ItemId, reach: &Reach, call: &Call<'_>) {
        let argument = call.taint(reach.parameter);
        let part = match &reach.part {
            Some(carried) => self.numbered_part(call, carried),
            None => argument.clone(),
        };
        // Who calls the function cannot see what it calculates, so every comparison counts there.
        if reach.part.is_none() && self.origins.is_compared_somewhere(&argument) {
            return;
        }
        let known = reach.part.as_ref().map(|part| &part.known);
        let roots = match known {
            Some(known) => self.open_roots(&part, &reach.needs, Some(known)),
            None => self.origins.roots(&part),
        };
        if roots.is_empty() || self.facts.is_ended() {
            return;
        }
        let through = reach.through.unwrap_or(Through {
            callee: item,
            caller: self.code.item,
        });
        for root in &roots {
            if let Root::Parameter(parameter) = *root {
                let carried = known.and_then(|known| self.carried_on(&part, known));
                self.found.summary.add(Reach {
                    parameter,
                    part: carried.filter(|carried| carried.parameter == parameter),
                    needs: reach.needs.clone(),
                    sink: reach.sink.clone(),
                    through: Some(through),
                });
            }
        }
        self.warn(&roots, &part, &reach.sink, Some(through));
    }

    /// A number of a parameter of the caller that a function gets, with what both know about it.
    fn carried_on(&self, part: &Taint, known: &Known) -> Option<Carried> {
        let [number] = part.numbers[..] else {
            return None;
        };
        let mut facts = self.facts.clone();
        self.values.learn(number, known, &mut facts);
        let seen = Seen {
            facts: &facts,
            ..self.seen()
        };
        self.carried(number, seen)
    }

    /// The value of the call.
    fn result(&mut self, item: ItemId, summary: &Summary, call: &Call<'_>) -> Taint {
        let mut result = Taint::default();
        for returned in &summary.returned {
            let mut one = Taint::default();
            for root in &returned.roots {
                let part = match *root {
                    Root::Source(source) => self.origins.root(Root::Source(source)),
                    Root::Parameter(parameter) => {
                        let step = Step::Call(item, self.text_argument(call, parameter));
                        self.origins.take(&call.taint(parameter), step).whole()
                    }
                };
                one = one.with(&part);
            }
            if returned.is_compared {
                self.origins.look(&one);
            }
            one.numbers = Vec::new();
            if let Some(known) = &returned.number {
                match (one.is_clean(), known.numbers.single()) {
                    (true, Some(single)) => {
                        let number = self.values.fixed(Numbers::one(single));
                        one = one.with_number(number);
                    }
                    (true, None) => {}
                    (false, _) => {
                        one = self.with_number(one, Numbers::all());
                        let numbers = mem::take(&mut one.numbers).into_iter();
                        let numbers = numbers.map(|number| self.values.with(number, known));
                        one.numbers = numbers.collect();
                    }
                }
            }
            result = result.with(&one);
        }
        result
    }

    /// The part of an argument that `path` leads to.
    fn part(&mut self, call: &Call<'_>, parameter: usize, path: &Path) -> Taint {
        let argument = call.taint(parameter);
        self.origins.follow(&argument, path)
    }

    /// The same with its number.
    fn numbered_part(&mut self, call: &Call<'_>, carried: &Carried) -> Taint {
        let part = self.part(call, carried.parameter, &carried.path);
        if part.is_clean() || !part.numbers.is_empty() {
            return part;
        }
        self.with_number(part, carried.of_type.clone())
    }

    /// What the function that was called knows about its parameters, about the arguments.
    fn known_here(&mut self, carried: Option<&[Carried]>, call: &Call<'_>) -> Facts {
        let Some(carried) = carried else {
            return Facts::ended();
        };
        let mut facts = Facts::default();
        for one in carried {
            let part = self.numbered_part(call, one);
            if !part.numbers.is_empty() {
                let number = self.number_of(&part);
                self.values.learn(number, &one.known, &mut facts);
            }
        }
        facts
    }

    /// A function said something about its arguments, and nobody knows what.
    pub(super) fn leave_arguments_in_doubt(&mut self, call: &Call<'_>) {
        if self.is_bool(call.id) {
            for taint in call.taints {
                self.origins.leave_all_in_doubt(taint, Doubt::All);
            }
        }
    }
}
