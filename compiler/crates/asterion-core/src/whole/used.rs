//! Removes what a program never uses, so that a target does not have to look at it.

use std::collections::VecDeque;
use std::mem;

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::traits::{Evidence, Implementation, Used};
use crate::tree::{Body, Expr, Failure, Function, Program};
use crate::whole::maps::{self, OfKeys};

/// Where a program starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entry {
    /// At `main`, for a build (PKG-11).
    Main,
    /// At each test.
    Tests,
}

/// Everything that a program can reach from where it starts.
#[derive(Debug, Clone)]
pub struct Reach {
    found: UnorderedSet<ItemId>,
    /// The functions of traits that something calls.
    called: UnorderedSet<ItemId>,
}

impl Reach {
    /// Whether the program can reach `item`.
    #[must_use]
    pub fn contains(&self, item: ItemId) -> bool {
        self.found.contains(&item)
    }
}

impl Program {
    /// The program with only what its tests need.
    #[must_use]
    pub fn for_tests(self) -> Self {
        let reach = self.reach(Entry::Tests);
        Self { main: None, ..self }.only(&reach)
    }

    /// The program with only what `main` needs.
    #[must_use]
    pub fn for_main(self) -> Self {
        let reach = self.reach(Entry::Main);
        Self {
            tests: Vec::new(),
            ..self
        }
        .only(&reach)
    }

    /// Everything that `main`, or each test, can reach: the functions that reached code calls or
    /// uses as a value, the values outside of functions that it uses, the implementations that its
    /// evidence chooses, and the functions of foreign code among them. A target needs nothing else.
    fn reach(&self, entry: Entry) -> Reach {
        let mut search = Search::new(self);
        match entry {
            Entry::Tests => {
                for test in &self.tests {
                    search.body(&test.body);
                    search.failures(&test.failures);
                }
            }
            Entry::Main => {
                if let Some(start) = &self.main {
                    search.left.push_back(start.function);
                    search.failures(&start.failures);
                }
            }
        }
        search.reach()
    }

    /// What this program can reach of `library`, which stands before it. All of its own code counts,
    /// also what nothing uses.
    #[must_use]
    pub fn reach_of(&self, library: &dyn LibraryCode) -> Reach {
        let mut search = Search::new(self);
        search.library = Some(library);
        search.all_of(self);
        search.reach()
    }

    /// What only the functions `starts` of this program can reach, in it and in `library`.
    #[must_use]
    pub fn reach_of_some(&self, starts: &[ItemId], library: &dyn LibraryCode) -> Reach {
        let mut search = Search::new(self);
        search.library = Some(library);
        search.left.extend(starts);
        search.reach()
    }

    /// This program with what it can reach of `library`. The declarations of the library stay as well:
    /// they only describe.
    #[must_use]
    pub fn after(self, library: &Self) -> Self {
        let reach = self.reach_of(&Made::of(library));
        library.only_reached(&reach).with(self)
    }

    /// This program, and then the code of `more`.
    #[must_use]
    pub fn with(mut self, more: Self) -> Self {
        self.functions.extend(more.functions);
        self.values.extend(more.values);
        self.foreign.extend(more.foreign);
        self.traits.extend(more.traits);
        self.implementations.extend(more.implementations);
        self.tests.extend(more.tests);
        self.points.extend(more.points);
        self.declared.extend(more.declared);
        self.main = more.main.or(self.main);
        self
    }

    /// A copy of what is in `reach`. Most of a library is not in it, and is never copied. Traits and
    /// implementations keep all of their functions, also those that nothing calls: the steps after
    /// this one read there which functions a type has.
    fn only_reached(&self, reach: &Reach) -> Self {
        let used = &reach.found;
        let functions = self.functions.iter().filter(|one| used.contains(&one.id));
        let values = self.values.iter().filter(|value| used.contains(value));
        let foreign = self.foreign.iter().filter(|one| used.contains(&one.id));
        let implementations = self.implementations.iter();
        let implementations = implementations.filter(|one| used.contains(&one.id));
        Self {
            functions: functions.cloned().collect(),
            values: values.copied().collect(),
            foreign: foreign.cloned().collect(),
            traits: self.traits.clone(),
            implementations: implementations.cloned().collect(),
            declared: self.declared.clone(),
            ..Self::default()
        }
    }

    /// Keeps the functions and implementations in `reach`. Everything that is left is in the same
    /// order as before. Traits only describe, so all of them stay. A function of a trait that nothing
    /// calls is left out of the trait and of each implementation, so that both keep the same
    /// functions in the same order.
    fn only(mut self, reach: &Reach) -> Self {
        let used = &reach.found;
        self.functions
            .retain(|function| used.contains(&function.id));
        self.values.retain(|value| used.contains(value));
        self.foreign.retain(|foreign| used.contains(&foreign.id));
        self.implementations
            .retain(|implementation| used.contains(&implementation.id));
        for described in &mut self.traits {
            let functions = &mut described.functions;
            functions.retain(|function| reach.called.contains(&function.id));
        }
        for implementation in &mut self.implementations {
            let members = &mut implementation.functions;
            members.retain(|member| reach.called.contains(&member.wanted));
        }
        self
    }
}

/// The code of a library, of which a program needs only a part. Whoever has it can make each part when
/// somebody asks for it.
pub trait LibraryCode {
    /// The function with this ID, or the one that calculates this value outside of functions.
    fn function(&self, id: ItemId) -> Option<&Function>;

    /// The implementation with this ID.
    fn implementation(&self, id: ItemId) -> Option<&Implementation>;
}

/// A library whose code is all there.
struct Made<'program> {
    functions: UnorderedMap<ItemId, &'program Function>,
    implementations: UnorderedMap<ItemId, &'program Implementation>,
}

impl<'program> Made<'program> {
    fn of(program: &'program Program) -> Self {
        let mut made = Self {
            functions: UnorderedMap::default(),
            implementations: UnorderedMap::default(),
        };
        for function in &program.functions {
            made.functions.insert(function.id, function);
        }
        for implementation in &program.implementations {
            made.implementations
                .insert(implementation.id, implementation);
        }
        made
    }
}

impl LibraryCode for Made<'_> {
    fn function(&self, id: ItemId) -> Option<&Function> {
        self.functions.get(&id).copied()
    }

    fn implementation(&self, id: ItemId) -> Option<&Implementation> {
        self.implementations.get(&id).copied()
    }
}

/// The search for everything that is used.
pub(crate) struct Search<'program> {
    program: Made<'program>,
    /// The code before that of the program.
    library: Option<&'program dyn LibraryCode>,
    found: UnorderedSet<ItemId>,
    /// The functions of traits that something calls.
    called: UnorderedSet<ItemId>,
    /// The functions of implementations that were found, by the function of the trait, as long as
    /// nothing calls that.
    waiting: UnorderedMap<ItemId, Vec<&'program Used>>,
    /// The functions of `Ord` that the runtime library calls for the keys of a map.
    of_keys: OfKeys,
    /// What was found, but not looked into yet, in the order in which it was found.
    left: VecDeque<ItemId>,
}

impl<'program> Search<'program> {
    pub(crate) fn new(program: &'program Program) -> Self {
        Self {
            program: Made::of(program),
            library: None,
            found: UnorderedSet::default(),
            called: UnorderedSet::default(),
            waiting: UnorderedMap::default(),
            of_keys: OfKeys::default(),
            left: VecDeque::new(),
        }
    }

    /// Starts at everything that `program` declares. Its traits and implementations keep all of
    /// their functions.
    fn all_of(&mut self, program: &'program Program) {
        let functions = program.functions.iter().map(|function| function.id);
        let implementations = program.implementations.iter().map(|one| one.id);
        self.left.extend(functions.chain(implementations));
        for described in &program.traits {
            for function in &described.functions {
                self.call(function.id);
            }
        }
        for implementation in &program.implementations {
            for member in &implementation.functions {
                self.call(member.wanted);
            }
        }
        for test in &program.tests {
            self.body(&test.body);
            self.failures(&test.failures);
        }
        if let Some(start) = &program.main {
            self.failures(&start.failures);
        }
    }

    pub(crate) fn finish(self) -> UnorderedSet<ItemId> {
        self.reach().found
    }

    /// Looks into everything that is left.
    fn reach(mut self) -> Reach {
        while let Some(item) = self.left.pop_front() {
            if !self.found.insert(item) {
                continue;
            }
            let library = self.library;
            let function = self.program.functions.get(&item).copied();
            if let Some(function) = function.or_else(|| library?.function(item)) {
                self.body(&function.body);
            }
            let implementation = self.program.implementations.get(&item).copied();
            let in_library = || library?.implementation(item);
            if let Some(implementation) = implementation.or_else(in_library) {
                self.implementation(implementation);
            }
        }
        Reach {
            found: self.found,
            called: self.called,
        }
    }

    /// Takes out what was found and not looked into, each once.
    pub(crate) fn take_found(&mut self) -> Vec<ItemId> {
        let mut seen = UnorderedSet::default();
        let found = mem::take(&mut self.left).into_iter();
        found.filter(|item| seen.insert(*item)).collect()
    }

    pub(crate) fn body(&mut self, body: &Body) {
        for (_, expr) in body.expressions.iter() {
            if let Expr::Call { used, .. } | Expr::Function(used) = expr {
                self.used(used);
            }
            if maps::order_in(body, expr).is_some() {
                for function in self.of_keys.start() {
                    self.call(function);
                }
            }
            if let Expr::Value(value) = expr {
                self.left.push_back(*value);
            }
            if let Expr::Perform { evidence, .. } = expr {
                for evidence in evidence {
                    self.evidence(evidence);
                }
            }
        }
    }

    /// A call through a type parameter does not say which implementation it reaches, so it reaches
    /// all of them. A function that nothing calls waits for a call.
    fn implementation(&mut self, implementation: &'program Implementation) {
        for function in self.of_keys.add(implementation) {
            self.call(function);
        }
        for member in &implementation.functions {
            if self.called.contains(&member.wanted) {
                self.used(&member.used);
            } else {
                self.waiting.or_default(member.wanted).push(&member.used);
            }
        }
        for required in &implementation.required {
            self.evidence(&required.evidence);
        }
    }

    /// The same, as if something called each of its functions.
    pub(crate) fn whole_implementation(&mut self, implementation: &Implementation) {
        for member in &implementation.functions {
            self.used(&member.used);
        }
        for required in &implementation.required {
            self.evidence(&required.evidence);
        }
    }

    /// The functions that write failures as text.
    pub(crate) fn failures(&mut self, failures: &[Failure]) {
        for failure in failures {
            self.used(&failure.text);
        }
    }

    fn used(&mut self, used: &Used) {
        // Otherwise, the function comes from an implementation, which is found where the evidence
        // for it is created.
        if used.member.is_none() {
            self.left.push_back(used.function);
        } else {
            self.call(used.function);
        }
        for evidence in &used.evidence {
            self.evidence(evidence);
        }
    }

    /// Notes a call of a function of a trait, and looks into it in each implementation so far.
    fn call(&mut self, wanted: ItemId) {
        if !self.called.insert(wanted) {
            return;
        }
        for used in mem::take(self.waiting.or_default(wanted)) {
            self.used(used);
        }
    }

    fn evidence(&mut self, evidence: &Evidence) {
        if let Evidence::Implementation { id, evidence, .. } = evidence {
            self.left.push_back(*id);
            for evidence in evidence {
                self.evidence(evidence);
            }
        }
    }
}
