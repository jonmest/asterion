//! `for` loops over the array adaptors `enumerate` and `zip` without the intermediate array
//! (EXP-19). The call is pure and its result is used only by the loop, so the loop reads the
//! source arrays by position and gives the pattern the two parts of each pair directly.

use asterion_abi::NumberType;
use asterion_core::{Expr, ExprId, Integer, Pattern, PatternId, Ty};
use asterion_mir::{Compared, Comparison, LocalId, Operator, Statement, Value};

use crate::code::function::{Lowering, Valued};
use crate::control::loops::ForLoop;
use crate::effects::Exit;
use crate::problem::{Lowered, Problem};
use crate::types;

/// What an adaptor loop reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Adaptor {
    Enumerate,
    Zip,
}

/// The position and the length of an adaptor loop.
struct Bounds {
    length: LocalId,
    position: LocalId,
}

/// What an adaptor loop reads its elements from.
struct Sources {
    first: LocalId,
    second: Option<LocalId>,
    first_ty: Ty,
    second_ty: Option<Ty>,
    adaptor: Adaptor,
}

impl Lowering<'_, '_> {
    /// The loop over an array that is the result of `enumerate` or `zip`, if the items are one of
    /// those calls of the standard library.
    pub(super) fn fused_array_loop(&mut self, found: &ForLoop) -> Lowered<Option<Valued>> {
        let Some((adaptor, arguments)) = self.adaptor_call(found.items) else {
            return Ok(None);
        };
        let sources = self.adaptor_sources(adaptor, &arguments)?;
        Ok(Some(self.run_adaptor(found, &sources)?))
    }

    /// The adaptor call that makes the items of a loop, and its arguments.
    fn adaptor_call(&self, items: ExprId) -> Option<(Adaptor, Vec<ExprId>)> {
        let Expr::Call {
            used, arguments, ..
        } = &self.body.expressions[items]
        else {
            return None;
        };
        if used.member.is_some() {
            return None;
        }
        let known = &self.context.iterations;
        let adaptor = if Some(used.function) == known.array_enumerate {
            Adaptor::Enumerate
        } else if Some(used.function) == known.array_zip {
            Adaptor::Zip
        } else {
            return None;
        };
        let arguments = arguments.to_vec();
        Some((adaptor, arguments))
    }

    /// Evaluates the source arrays of an adaptor call.
    fn adaptor_sources(&mut self, adaptor: Adaptor, arguments: &[ExprId]) -> Lowered<Sources> {
        let count = match adaptor {
            Adaptor::Enumerate => 1,
            Adaptor::Zip => 2,
        };
        if arguments.len() != count {
            return Err(Problem::Broken("an array adaptor with other arguments"));
        }
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.expression(*argument)?);
        }
        let first = values.first().ok_or(Problem::Broken("no source array"))?;
        let Ty::Array(first_ty) = &first.ty else {
            return Err(Problem::Broken("an array adaptor over something else"));
        };
        let (second, second_ty) = match values.get(1) {
            Some(second) => {
                let Ty::Array(ty) = &second.ty else {
                    return Err(Problem::Broken("an array adaptor over something else"));
                };
                (Some(second.local), Some((**ty).clone()))
            }
            None => (None, None),
        };
        Ok(Sources {
            first: first.local,
            second,
            first_ty: (**first_ty).clone(),
            second_ty,
            adaptor,
        })
    }

    /// The loop that reads the source arrays by position.
    fn run_adaptor(&mut self, found: &ForLoop, sources: &Sources) -> Lowered<Valued> {
        let length = self.adaptor_length(sources)?;
        let usize = Ty::Integer(Integer::Usize);
        let zero = self.number(usize.clone(), 0)?;
        let position = self.assign("position", usize.clone(), Value::Copy(zero.local))?;
        let label = self.loop_label(found.id);
        self.exits.push(Exit::Loop(label));
        let bounds = Bounds {
            length: length.local,
            position: position.local,
        };
        let block = self.block(|this| this.adaptor_round(found, sources, &bounds, label));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(label, block));
        self.unit()
    }

    /// The number of rounds of an adaptor loop.
    fn adaptor_length(&mut self, sources: &Sources) -> Lowered<Valued> {
        let usize = Ty::Integer(Integer::Usize);
        let first = self.assign("length", usize.clone(), Value::Length(sources.first))?;
        let Adaptor::Zip = sources.adaptor else {
            return Ok(first);
        };
        let second_source = sources
            .second
            .ok_or(Problem::Broken("a zip without its second array"))?;
        let second = self.assign("length", usize.clone(), Value::Length(second_source))?;
        let result = self.local_of("length", &usize)?;
        self.emit(Statement::Declare(result));
        let less = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(NumberType::Usize),
            left: first.local,
            right: second.local,
        };
        let less = self.assign("less", Ty::Bool, less)?;
        let (take_first, ()) = self.block(|this| {
            this.emit(Statement::Set(result, first.local));
            Ok(())
        })?;
        let (take_second, ()) = self.block(|this| {
            this.emit(Statement::Set(result, second.local));
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: less.local,
            then: take_first,
            otherwise: take_second,
        });
        Ok(Valued {
            local: result,
            ty: usize,
        })
    }

    /// One round of an adaptor loop.
    fn adaptor_round(
        &mut self,
        found: &ForLoop,
        sources: &Sources,
        bounds: &Bounds,
        label: asterion_mir::LabelId,
    ) -> Lowered<()> {
        let usize = Ty::Integer(Integer::Usize);
        let position = bounds.position;
        let inside = Value::Compare {
            operator: Comparison::Less,
            compared: Compared::Number(NumberType::Usize),
            left: position,
            right: bounds.length,
        };
        let inside = self.assign("inside", Ty::Bool, inside)?;
        self.leave_unless(inside.local, label);
        let index = self.assign("index", usize.clone(), Value::Copy(position))?;
        let one = self.number(usize.clone(), 1)?;
        let next = Value::Wrapping {
            operator: Operator::Add,
            number: types::integer_type(Integer::Usize),
            left: position,
            right: one.local,
        };
        let next = self.assign("position", usize, next)?;
        self.emit(Statement::Set(position, next.local));
        let first = self.assign(
            "element",
            sources.first_ty.clone(),
            Value::Element(sources.first, index.local),
        )?;
        let second = match &sources.adaptor {
            Adaptor::Enumerate => None,
            Adaptor::Zip => {
                let source = sources
                    .second
                    .ok_or(Problem::Broken("a zip without its second array"))?;
                let ty = sources
                    .second_ty
                    .clone()
                    .ok_or(Problem::Broken("a zip without a second type"))?;
                let read = Value::Element(source, index.local);
                Some(self.assign("element", ty, read)?)
            }
        };
        match (&sources.adaptor, second) {
            (Adaptor::Enumerate, None) => {
                self.bind_pair_pattern(found.item, &index, &first)?;
            }
            (Adaptor::Zip, Some(second)) => {
                self.bind_pair_pattern(found.item, &first, &second)?;
            }
            _ => return Err(Problem::Broken("an adaptor loop with the wrong elements")),
        }
        self.expression(found.round)?;
        Ok(())
    }

    /// Gives a pair pattern its two parts without making a pair, or makes the pair for any other
    /// pattern.
    fn bind_pair_pattern(
        &mut self,
        pattern: PatternId,
        first: &Valued,
        second: &Valued,
    ) -> Lowered<()> {
        match &self.body.patterns[pattern] {
            Pattern::Any => Ok(()),
            Pattern::Tuple(parts) => {
                let [left, right] = &parts[..] else {
                    return Err(Problem::Broken("a tuple pattern with another length"));
                };
                self.bind_pattern(*left, first)?;
                self.bind_pattern(*right, second)
            }
            Pattern::Variable(..)
            | Pattern::Literal(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_)
            | Pattern::Or(_) => {
                let ty = Ty::Tuple(vec![first.ty.clone(), second.ty.clone()].into());
                let fields = vec![first.local, second.local];
                let pair = self.assign("pair", ty, Value::New { tag: 0, fields })?;
                self.bind_pattern(pattern, &pair)
            }
        }
    }
}
