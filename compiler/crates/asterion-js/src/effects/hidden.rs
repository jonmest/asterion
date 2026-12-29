//! The parameters of generic functions that only exist in JavaScript.

use asterion_core::{
    Body, Clause, Effects, Evidence, Expr, Function, Implementation, Member, Program, Ty, Used,
};
use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::keys;

/// What a function needs to know about one of its type parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Need {
    /// The type as text, for the keys of handlers.
    Text,
    /// The mark under which the handlers for these effects are found. With it, a failure that the
    /// type parameter hides passes through a handler for the same kind (EFF-30).
    Mark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hidden {
    /// The position of the type parameter.
    pub(crate) position: usize,
    pub(crate) need: Need,
}

impl Hidden {
    /// The name of the parameter, if the type parameters of the function have these names.
    pub(crate) fn parameter(self, names: &[String]) -> Option<String> {
        let name = names.get(self.position)?;
        Some(match self.need {
            Need::Text => keys::parameter(name),
            Need::Mark => mark(name),
        })
    }
}

/// The variable with the mark of a type parameter.
pub(crate) fn mark(name: &str) -> String {
    format!("${name}$mark")
}

/// An operation of an effect.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OperationKey {
    effect: ItemId,
    name: String,
}

/// The hidden parameters of all functions.
#[derive(Debug, Default)]
pub(crate) struct HiddenParameters {
    all: UnorderedMap<ItemId, Vec<Hidden>>,
    /// For operations with type parameters of their own, those whose text a clause needs, by their
    /// positions (EFF-02). A call passes them before the evidence.
    operations: UnorderedMap<OperationKey, Vec<usize>>,
    /// The names of the associated types that are needed as text, such as `Item`. All
    /// implementations with such a type pass its text along.
    types: UnorderedSet<String>,
}

/// A function or implementation that is used, and its type arguments.
#[derive(Clone, Copy)]
pub(crate) struct Use<'program> {
    item: ItemId,
    pub(crate) types: &'program [Ty],
    /// Whether the implementation already knows about the first type argument, because the function
    /// is called through it.
    is_member: bool,
}

impl HiddenParameters {
    /// A function needs what its own code needs, and what the functions it uses need. An
    /// implementation passes on what its functions need. This goes on until nothing changes, because
    /// functions can use each other in circles.
    pub(crate) fn new(program: &Program) -> Self {
        let mut result = Self::default();
        let wanted = program.traits.iter().flat_map(|of| &of.functions);
        for function in wanted {
            // Whoever catches one of these effects marks the others, whatever the implementation
            // does (EFF-30).
            let names = function.type_parameters.iter().enumerate();
            let marked = names.filter(|(_, name)| is_mixed(&function.effects, name));
            let marked = marked.map(|(position, _)| Hidden {
                position,
                need: Need::Mark,
            });
            result.add(function.id, &marked.collect::<Vec<_>>());
        }
        let mut is_changed = true;
        while is_changed {
            is_changed = false;
            for function in &program.functions {
                let types = result.types_in(uses_in(&function.body));
                let types = types.into_iter().chain(keys_in(&function.body));
                let types = types.chain(result.texts_of_operations(&function.body));
                is_changed |= result.add_types(types.collect());
                let needs = result.needs(function);
                is_changed |= result.add(function.id, &needs);
            }
            let tests = program.tests.iter().map(|test| &test.body);
            let functions = program.functions.iter().map(|function| &function.body);
            let bodies = functions.chain(tests);
            for body in bodies {
                is_changed |= result.add_clauses(body);
            }
            for implementation in &program.implementations {
                let chosen = implementation.types.iter();
                let chosen = chosen.filter(|chosen| result.needs_type(&chosen.name));
                let chosen = chosen.map(|chosen| &chosen.ty);
                let types = result.types_in(uses_of(implementation).into_iter());
                let types = types.into_iter().chain(chosen).collect();
                is_changed |= result.add_types(types);
                let needs = result.needs_of_implementation(implementation);
                is_changed |= result.add(implementation.id, &needs);
                for member in &implementation.functions {
                    is_changed |= result.share(member);
                }
            }
        }
        result
    }

    /// The positions of the type parameters of an operation whose text a call passes on.
    pub(crate) fn of_operation(&self, effect: ItemId, name: &str) -> &[usize] {
        let key = OperationKey {
            effect,
            name: name.to_owned(),
        };
        self.operations.get(&key).map_or(&[], Vec::as_slice)
    }

    /// Notes the type parameters of clauses whose text their code needs. Returns whether one of them
    /// is new.
    fn add_clauses(&mut self, body: &Body) -> bool {
        let mut is_changed = false;
        for (_, expr) in body.expressions.iter() {
            let Expr::Handle { handlers, .. } = expr else {
                continue;
            };
            for handler in handlers {
                let Ty::Effect { id, .. } = &body.variables[handler.variable].ty else {
                    continue;
                };
                for clause in &handler.clauses {
                    is_changed |= self.add_clause(body, *id, clause);
                }
            }
        }
        is_changed
    }

    /// Notes the type parameters of a clause whose text its code needs.
    fn add_clause(&mut self, body: &Body, effect: ItemId, clause: &Clause) -> bool {
        let names = clause.type_parameters.iter().enumerate();
        let needed = names.filter(|(_, name)| self.needs_text(body, name));
        let needed: Vec<_> = needed.map(|(position, _)| position).collect();
        let key = OperationKey {
            effect,
            name: clause.operation.clone(),
        };
        let mut known = self.operations.get(&key).cloned().unwrap_or_default();
        let count = known.len();
        known.extend(needed);
        known.sort_unstable();
        known.dedup();
        let is_changed = known.len() > count;
        self.operations.insert(key, known);
        is_changed
    }

    /// The type arguments of operations in the code that are passed on as text.
    fn texts_of_operations<'program>(&self, body: &'program Body) -> Vec<&'program Ty> {
        let mut found = Vec::new();
        for (_, expr) in body.expressions.iter() {
            let Expr::Perform {
                operation,
                types,
                effects,
                ..
            } = expr
            else {
                continue;
            };
            let Some(Ty::Effect { id, .. }) = effects.row.parts().next() else {
                continue;
            };
            let positions = self.of_operation(*id, operation).iter();
            found.extend(positions.filter_map(|position| types.get(*position)));
        }
        found
    }

    pub(crate) fn of(&self, function: ItemId) -> &[Hidden] {
        self.all.get(&function).map_or(&[], Vec::as_slice)
    }

    /// Whether the text of an associated type with this name is needed while the program runs.
    pub(crate) fn needs_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }

    /// The type arguments that are needed as text.
    fn types_in<'program>(&self, uses: impl Iterator<Item = Use<'program>>) -> Vec<&'program Ty> {
        let mut found = Vec::new();
        for used in uses {
            let hidden = self.of(used.item).iter();
            let hidden = hidden.filter(|hidden| hidden.need == Need::Text);
            found.extend(hidden.filter_map(|hidden| used.types.get(hidden.position)));
        }
        found
    }

    /// Remembers the associated types in types that are needed as text. Returns whether one of them
    /// is new.
    fn add_types(&mut self, mut types: Vec<&Ty>) -> bool {
        let mut is_changed = false;
        while let Some(ty) = types.pop() {
            if let Ty::Associated(ty) = ty {
                is_changed |= self.types.insert(ty.name.clone());
            }
            types.extend(ty.parts());
        }
        is_changed
    }

    /// Returns whether one of these is new.
    fn add(&mut self, item: ItemId, needs: &[Hidden]) -> bool {
        let mut all = self.of(item).to_vec();
        let count = all.len();
        for need in needs {
            if !all.contains(need) {
                all.push(*need);
            }
        }
        all.sort_by_key(|hidden| (hidden.position, hidden.need));
        let is_changed = all.len() > count;
        self.all.insert(item, all);
        is_changed
    }

    /// A call through a trait does not know which implementation it reaches. So all of them have the
    /// same hidden parameters for the type parameters of the function itself.
    fn share(&mut self, member: &Member) -> bool {
        let own = member.used.function;
        if own == member.wanted {
            return false;
        }
        // In a trait, only `Self` comes from around the function.
        let (outer, wanted_outer) = (member.used.types.len(), 1);
        let moved = |needs: &[Hidden], from: usize, to: usize| -> Vec<Hidden> {
            let inner = needs.iter().filter(|hidden| hidden.position >= from);
            let inner = inner.map(|hidden| Hidden {
                position: hidden.position - from + to,
                ..*hidden
            });
            inner.collect()
        };
        let for_trait = moved(self.of(own), outer, wanted_outer);
        let is_changed = self.add(member.wanted, &for_trait);
        let for_own = moved(self.of(member.wanted), wanted_outer, outer);
        self.add(own, &for_own) || is_changed
    }

    fn needs_of_implementation(&self, implementation: &Implementation) -> Vec<Hidden> {
        let names = implementation.type_parameters.iter().enumerate();
        let uses = uses_of(implementation);
        let needed = names.filter(|(_, name)| {
            let mut chosen = implementation.types.iter();
            chosen.any(|chosen| self.needs_type(&chosen.name) && has(&chosen.ty, name))
                || self.passes_on(uses.iter().copied(), Need::Text, |ty| has(ty, name))
        });
        let needed = needed.map(|(position, _)| Hidden {
            position,
            need: Need::Text,
        });
        needed.collect()
    }

    fn needs(&self, function: &Function) -> Vec<Hidden> {
        let mut needs = Vec::new();
        for (position, name) in function.type_parameters.iter().enumerate() {
            if self.needs_text(&function.body, name) {
                let need = Need::Text;
                needs.push(Hidden { position, need });
            }
            if self.needs_mark(&function.body, name) {
                let need = Need::Mark;
                needs.push(Hidden { position, need });
            }
        }
        needs
    }

    fn needs_text(&self, body: &Body, name: &str) -> bool {
        keys_in(body).any(|ty| has(ty, name))
            || self
                .texts_of_operations(body)
                .iter()
                .any(|ty| has(ty, name))
            || self.passes_on(uses_in(body), Need::Text, |ty| has(ty, name))
    }

    fn needs_mark(&self, body: &Body, name: &str) -> bool {
        let mut expressions = body.expressions.iter();
        is_mixed(&body.effects, name)
            || expressions.any(|(_, expr)| {
                if let Expr::Closure { effects, .. } = expr {
                    return is_mixed(effects, name);
                }
                let effects = effects_of(expr);
                effects.is_some_and(|effects| {
                    !effects.handlers.is_empty() && has_effect(&effects.row, name)
                })
            })
            || self.passes_on(uses_in(body), Need::Mark, |ty| {
                single_parameter(ty) == Some(name)
            })
    }

    /// Whether something that is used has this need for a type that `is_wanted`.
    fn passes_on<'program>(
        &self,
        mut uses: impl Iterator<Item = Use<'program>>,
        need: Need,
        is_wanted: impl Fn(&Ty) -> bool,
    ) -> bool {
        uses.any(|used| {
            let first = usize::from(used.is_member);
            let mut hidden = self.of(used.item).iter();
            hidden.any(|hidden| {
                hidden.need == need
                    && hidden.position >= first
                    && used.types.get(hidden.position).is_some_and(&is_wanted)
            })
        })
    }
}

/// Whether effects consist of those that a type parameter stands for, and others.
fn is_mixed(row: &Ty, name: &str) -> bool {
    has_effect(row, name) && row.parts().count() > 1
}

/// The type arguments of the operations in the code (EFF-02).
pub(crate) fn performed_types(body: &Body) -> impl Iterator<Item = &Ty> {
    body.expressions.iter().flat_map(|(_, expr)| {
        if let Expr::Perform { types, .. } = expr {
            return &types[..];
        }
        &[]
    })
}

/// The effects that the code of a function needs keys for.
pub(crate) fn keys_in(body: &Body) -> impl Iterator<Item = &Ty> {
    let effects = body.expressions.iter().filter_map(|(_, expr)| {
        let is_operation = matches!(expr, Expr::Perform { .. });
        // An operation looks for its handler if there is none around it. Other calls without one
        // around them pass all handlers on.
        effects_of(expr).filter(|effects| is_operation == effects.handlers.is_empty())
    });
    let effects = effects.flat_map(|effects| effects.row.parts());
    effects.filter(|effect| matches!(effect, Ty::Effect { .. }))
}

/// The functions and implementations that the code uses.
pub(crate) fn uses_in(body: &Body) -> impl Iterator<Item = Use<'_>> {
    body.expressions.iter().flat_map(|(_, expr)| {
        if let Expr::Call { used, .. } | Expr::Function(used) = expr {
            return uses_of_function(used);
        }
        Vec::new()
    })
}

/// The functions that an implementation consists of, and other implementations that it needs.
pub(crate) fn uses_of(implementation: &Implementation) -> Vec<Use<'_>> {
    let functions = implementation.functions.iter();
    let mut uses: Vec<_> = functions
        .flat_map(|member| uses_of_function(&member.used))
        .collect();
    for required in &implementation.required {
        add_uses(&required.evidence, &mut uses);
    }
    uses
}

fn uses_of_function(used: &Used) -> Vec<Use<'_>> {
    let mut all = vec![Use {
        item: used.function,
        types: &used.types,
        is_member: used.member.is_some(),
    }];
    for evidence in &used.evidence {
        add_uses(evidence, &mut all);
    }
    all
}

fn add_uses<'program>(evidence: &'program Evidence, uses: &mut Vec<Use<'program>>) {
    if let Evidence::Implementation {
        id,
        types,
        evidence,
    } = evidence
    {
        uses.push(Use {
            item: *id,
            types,
            is_member: false,
        });
        for evidence in evidence {
            add_uses(evidence, uses);
        }
    }
}

/// The name of the type parameter in `{E}`.
pub(crate) fn single_parameter(row: &Ty) -> Option<&str> {
    let parameter = parameter(row)?;
    (row.parts().count() == 1).then_some(parameter)
}

/// The name of the type parameter in `{Fail[i32] | E}`. A row has at most one (EFF-08).
pub(crate) fn parameter(row: &Ty) -> Option<&str> {
    row.parts().find_map(|effect| {
        if let Ty::Parameter(name) = effect {
            return Some(name.as_str());
        }
        None
    })
}

fn effects_of(expr: &Expr) -> Option<&Effects> {
    if let Expr::Call { effects, .. }
    | Expr::Apply { effects, .. }
    | Expr::Perform { effects, .. }
    | Expr::BuiltIn { effects, .. } = expr
    {
        return Some(effects);
    }
    None
}

fn has_effect(row: &Ty, name: &str) -> bool {
    parameter(row) == Some(name)
}

/// Whether a type contains a type parameter.
fn has(ty: &Ty, name: &str) -> bool {
    matches!(ty, Ty::Parameter(parameter) if parameter == name)
        || ty.parts().any(|part| has(part, name))
}
