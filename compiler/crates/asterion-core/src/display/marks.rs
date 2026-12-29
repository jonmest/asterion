//! Which tests can give another result after a change of the code (CMD-02).

use std::fmt::{self, Display, Formatter};
use std::hash::{DefaultHasher, Hash, Hasher};

use asterion_span::ItemId;

use crate::traits::Implementation;
use crate::tree::{Function, Program, Test};
use crate::whole::Search;

/// A part of a program as text, which does not say where the code is.
struct Text<'program> {
    program: &'program Program,
    part: Part<'program>,
}

enum Part<'program> {
    Function(&'program Function),
    Implementation(&'program Implementation),
    Test(&'program Test),
}

impl Display for Text<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.part {
            Part::Function(function) => self.program.function(f, function),
            Part::Implementation(implementation) => self.program.implementation(f, implementation),
            Part::Test(test) => self.program.test(f, test),
        }
    }
}

impl Program {
    /// A number for each test, made from its code and from all code that it can reach. Two versions
    /// of a program that give a test the same number give it the same result, unless it reads
    /// something from outside of the program.
    #[must_use]
    pub fn marks_of_tests(&self) -> Vec<u64> {
        let mark = |part| {
            hash(
                &Text {
                    program: self,
                    part,
                }
                .to_string(),
            )
        };
        let functions = self.functions.iter();
        let functions = functions.map(|function| (function.id, mark(Part::Function(function))));
        let implementations = self.implementations.iter();
        let implementations =
            implementations.map(|found| (found.id, mark(Part::Implementation(found))));
        let parts: Vec<(ItemId, u64)> = functions.chain(implementations).collect();
        let tests = self.tests.iter().map(|test| {
            let mut search = Search::new(self);
            search.body(&test.body);
            let found = search.finish();
            let mut hasher = DefaultHasher::new();
            mark(Part::Test(test)).hash(&mut hasher);
            let reached = parts.iter().filter(|(id, _)| found.contains(id));
            for (_, mark) in reached {
                mark.hash(&mut hasher);
            }
            hasher.finish()
        });
        tests.collect()
    }
}

fn hash(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}
