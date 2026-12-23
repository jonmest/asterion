//! Which functions of traits are copied, and where the copies are used.

use std::collections::VecDeque;
use std::{mem, slice};

use asterion_span::{ItemId, UnorderedMap};

use crate::copies::body;
use crate::copies::simple::Simple;
use crate::copies::within::{Implementations, Outside, Within};
use crate::traits::{Evidence, Implementation, Member, Need, Trait, Used};
use crate::tree::{Failure, Function, Program};
use crate::ty::{FunctionType, Ty};

/// How often a call is followed from one implementation to the next, as from an `opaque` type to the
/// type inside of it. More than this is a circle, which the checker reports.
const STEPS: usize = 64;

impl Program {
    /// Makes the functions that have a body in a trait for each type that a call knows (TYP-70), and
    /// calls the functions of an implementation directly where it is known.
    #[must_use]
    pub fn with_functions_for_types(mut self) -> Self {
        let implementations = mem::take(&mut self.implementations);
        let mut all = Implementations::default();
        for implementation in &implementations {
            all.insert(implementation.id, implementation);
        }
        let written = Written::of(&self);
        let simple = Simple::new(&implementations, &self.functions, self.known.ord);
        let mut copies = Copies {
            written: &written,
            all: &all,
            made: UnorderedMap::default(),
            left: VecDeque::new(),
            functions: Vec::new(),
            types: Vec::new(),
        };
        for function in &mut self.functions {
            copies.change(function, &simple);
        }
        for test in &mut self.tests {
            body::change_uses(&mut test.body, |used| copies.used(used));
            simple.change(&mut test.body);
            copies.failures(&mut test.failures);
        }
        if let Some(start) = &mut self.main {
            copies.failures(&mut start.failures);
        }
        // A copy can need other copies.
        while let Some(mut function) = copies.left.pop_front() {
            copies.change(&mut function, &simple);
            copies.functions.push(function);
        }
        let Copies {
            functions, types, ..
        } = copies;
        self.functions.extend(functions);
        self.declared.functions.extend(types);
        self.implementations = implementations;
        self
    }
}

/// The functions with a body in traits.
struct Written {
    functions: UnorderedMap<ItemId, (Function, FunctionType)>,
    /// The traits with types that implementations choose, also through those that they require.
    with_types: UnorderedMap<ItemId, ()>,
}

impl Written {
    fn of(program: &Program) -> Self {
        let mut wanted = UnorderedMap::default();
        let functions = program.traits.iter().flat_map(|of| &of.functions);
        for function in functions {
            wanted.insert(function.id, ());
        }
        let mut types = UnorderedMap::default();
        for ty in &program.declared.functions {
            if wanted.get(&ty.id).is_some() {
                types.insert(ty.id, ty);
            }
        }
        let mut functions = UnorderedMap::default();
        for function in &program.functions {
            if let Some(ty) = types.get(&function.id) {
                functions.insert(function.id, (function.clone(), (*ty).clone()));
            }
        }
        Self {
            functions,
            with_types: with_types(&program.traits),
        }
    }
}

fn with_types(traits: &[Trait]) -> UnorderedMap<ItemId, ()> {
    let mut found = UnorderedMap::default();
    let mut has_grown = true;
    while has_grown {
        has_grown = false;
        for of in traits {
            let mut required = of.required.iter();
            let has_types =
                !of.types.is_empty() || required.any(|required| found.get(required).is_some());
            if has_types && found.insert(of.id, ()).is_none() {
                has_grown = true;
            }
        }
    }
    found
}

/// A function of a trait and an implementation of the trait.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    function: ItemId,
    implementation: ItemId,
    /// The types of numbers that the implementation is for, such as `i64` for `Range[i64]`, or nothing if
    /// the copy is for all types. How a range counts depends on the type, so a copy for all of them
    /// would ask the evidence for each number.
    numbers: Box<[Ty]>,
}

struct Copies<'program> {
    written: &'program Written,
    all: &'program Implementations<'program>,
    /// The copies, or `None` for a function that Core cannot copy for the implementation.
    made: UnorderedMap<Key, Option<ItemId>>,
    /// The copies whose calls are as they were in the trait.
    left: VecDeque<Function>,
    functions: Vec<Function>,
    types: Vec<FunctionType>,
}

impl Copies<'_> {
    fn change(&mut self, function: &mut Function, simple: &Simple) {
        body::change_uses(&mut function.body, |used| self.used(used));
        simple.change(&mut function.body);
    }

    fn failures(&mut self, failures: &mut [Failure]) {
        for failure in failures {
            if let Some(used) = self.used(&failure.text) {
                failure.text = used;
            }
        }
    }

    /// The function that a use of a function means, if its evidence says so. `None` if it stays.
    fn used(&mut self, used: &Used) -> Option<Used> {
        let mut found: Option<Used> = None;
        for _ in 0..STEPS {
            let Some(next) = self.next(found.as_ref().unwrap_or(used)) else {
                break;
            };
            let is_known = next.member.is_none();
            found = Some(next);
            if is_known && !self.is_written(found.as_ref()) {
                break;
            }
        }
        found
    }

    /// Whether this is a function with a body in a trait.
    fn is_written(&self, used: Option<&Used>) -> bool {
        used.is_some_and(|used| self.written.functions.get(&used.function).is_some())
    }

    /// One step from a use to the function that is meant.
    fn next(&mut self, used: &Used) -> Option<Used> {
        let (own, others) = used.evidence.split_first()?;
        let Evidence::Implementation {
            id,
            types,
            evidence,
        } = own
        else {
            return None;
        };
        let implementation = *self.all.get(id)?;
        let after = used.types.get(1..)?;
        if used.member.is_none() {
            // Another function can have the evidence first as well.
            let (function, _) = self.written.functions.get(&used.function)?;
            if function.needs.first()?.of != implementation.of {
                return None;
            }
            if is_for_numbers(implementation, types, evidence) {
                let key = Key {
                    function: used.function,
                    implementation: *id,
                    numbers: types.clone(),
                };
                return Some(Used {
                    function: self.copy(key, implementation, evidence)?,
                    types: after.into(),
                    evidence: others.into(),
                    member: None,
                });
            }
            let key = Key {
                function: used.function,
                implementation: *id,
                numbers: Box::default(),
            };
            return Some(Used {
                function: self.copy(key, implementation, &[])?,
                types: [types, after].concat().into(),
                evidence: [evidence, others].concat().into(),
                member: None,
            });
        }
        let mut members = implementation.functions.iter();
        let Member { used: inside, .. } = members.find(|member| member.wanted == used.function)?;
        let outside = Within::nothing(self.all);
        let within = outside.implementation(implementation, types, evidence, Some(own));
        let inside = within.used(inside)?;
        Some(Used {
            types: [&inside.types, after].concat().into(),
            evidence: [&inside.evidence, others].concat().into(),
            ..inside
        })
    }

    /// The copy of a function for an implementation. `evidence` is that for the types of numbers.
    fn copy(
        &mut self,
        key: Key,
        implementation: &Implementation,
        evidence: &[Evidence],
    ) -> Option<ItemId> {
        if let Some(made) = self.made.get(&key) {
            return *made;
        }
        let made = self.make(&key, implementation, evidence);
        let id = made.as_ref().map(|(function, _)| function.id);
        self.made.insert(key, id);
        if let Some((function, ty)) = made {
            self.left.push_back(function);
            self.types.push(ty);
        }
        id
    }

    fn make(
        &self,
        key: &Key,
        implementation: &Implementation,
        for_numbers: &[Evidence],
    ) -> Option<(Function, FunctionType)> {
        let (function, ty) = self.written.functions.get(&key.function)?;
        let (itself, _) = function.type_parameters.split_first()?;
        let (first, _) = function.needs.split_first()?;
        let head = self.head(function, implementation, &key.numbers)?;
        // The needs of the implementation, which come first, if its types are not known.
        let own_count = head.own_needs;
        let mut evidence = vec![Evidence::Implementation {
            id: key.implementation,
            types: head.stand_for.clone(),
            evidence: if key.numbers.is_empty() {
                (0..own_count).map(parameter).collect()
            } else {
                for_numbers.into()
            },
        }];
        evidence.extend((own_count..head.needs.len()).map(parameter));

        let outside = Within {
            names: &implementation.type_parameters,
            types: &head.stand_for,
            ..Within::nothing(self.all)
        };
        let target = outside.ty(&implementation.target)?;
        let within = Within {
            names: slice::from_ref(itself),
            types: slice::from_ref(&target),
            needs: slice::from_ref(first),
            evidence: &evidence,
            more: isize::try_from(own_count).ok()? - 1,
            outside: Some(Outside {
                names: &head.names,
                needs: &head.needs,
            }),
            ..Within::nothing(self.all)
        };
        let id = ItemId {
            file: key.implementation.file,
            name: key.function.name,
            // Nobody writes so many declarations with one name.
            earlier_duplicates: FIRST.checked_add(u32::try_from(self.made.len()).ok()?)?,
        };
        let name = function.name.rsplit_once('.').map_or("", |(_, name)| name);
        let fixed = within.fixed(&function.fixed)?;
        let body = within.body(&function.body)?;
        let parameters = within.types(&ty.parameters)?;
        let result = within.ty(&ty.result)?;
        let copy = Function {
            id,
            name: format!("{}.{name}", called(implementation, &key.numbers)),
            type_parameters: head.names.clone(),
            outer: head.outer,
            needs: head.needs,
            fixed,
            body,
        };
        let ty = FunctionType {
            id,
            type_parameters: head.names,
            parameters,
            result,
        };
        Some((copy, ty))
    }

    /// The type parameters and needs of the copy of a function. `None` if Core cannot say one.
    fn head(
        &self,
        function: &Function,
        implementation: &Implementation,
        numbers: &[Ty],
    ) -> Option<Head> {
        let (_, own) = function.type_parameters.split_first()?;
        let (_, needs) = function.needs.split_first()?;
        // What the evidence of these would have to say about `I.Item`, Core keeps with the function
        // of the implementation, and not with the implementation.
        let mut of_implementation = implementation.needs.iter();
        let has_types = |need: &Need| self.written.with_types.get(&need.of).is_some();
        if of_implementation.any(has_types) || needs.iter().any(|need| need.parameter == 0) {
            return None;
        }
        if !numbers.is_empty() {
            let moved = needs.iter().map(|need| Need {
                parameter: need.parameter - 1,
                of: need.of,
            });
            return Some(Head {
                names: own.to_vec(),
                outer: 0,
                stand_for: numbers.into(),
                own_needs: 0,
                needs: moved.collect(),
            });
        }
        // Those of the implementation come first. No two have the same name.
        let outer = implementation.type_parameters.iter();
        let outer: Vec<_> = outer
            .map(|name| unused(name, &function.type_parameters))
            .collect();
        let moved = needs.iter().map(|need| Need {
            parameter: need.parameter + outer.len() - 1,
            of: need.of,
        });
        Some(Head {
            names: [&outer[..], own].concat(),
            needs: implementation.needs.iter().copied().chain(moved).collect(),
            own_needs: implementation.needs.len(),
            outer: outer.len(),
            stand_for: outer.into_iter().map(Ty::Parameter).collect(),
        })
    }
}

/// What comes before the parameters of a copy.
struct Head {
    /// The names of the type parameters.
    names: Vec<String>,
    /// How many of them belong to the implementation.
    outer: usize,
    /// What the type parameters of the implementation are in the copy.
    stand_for: Box<[Ty]>,
    needs: Vec<Need>,
    /// How many of them belong to the implementation.
    own_needs: usize,
}

/// The evidence for the need at a position.
fn parameter(position: usize) -> Evidence {
    Evidence::Parameter {
        position,
        path: Box::default(),
    }
}

/// Whether an implementation with needs is used for types of numbers, such as `Range[i64]`. There are
/// only a few of them, so the program does not grow much.
fn is_for_numbers(implementation: &Implementation, types: &[Ty], evidence: &[Evidence]) -> bool {
    let is_known = |evidence: &Evidence| match evidence {
        Evidence::Implementation { evidence, .. } => evidence.is_empty(),
        Evidence::Parameter { .. } | Evidence::Own => false,
    };
    !implementation.needs.is_empty()
        && types
            .iter()
            .all(|ty| matches!(ty, Ty::Integer(_) | Ty::Float(_)))
        && evidence.iter().all(is_known)
}

/// The name of an implementation, with the types of numbers that it is for.
fn called(implementation: &Implementation, numbers: &[Ty]) -> String {
    let name = &implementation.name;
    match name.rsplit_once('[').filter(|_| !numbers.is_empty()) {
        Some((before, _)) => {
            let numbers: Vec<_> = numbers.iter().map(ToString::to_string).collect();
            format!("{before}[{}]", numbers.join(", "))
        }
        None => name.clone(),
    }
}

/// The number of the first copy among declarations with one name in one file.
const FIRST: u32 = 1 << 30;

/// The name of a type parameter, or another one if the function has it already.
fn unused(name: &str, others: &[String]) -> String {
    let mut name = name.to_owned();
    while others.contains(&name) {
        name.push('_');
    }
    name
}
