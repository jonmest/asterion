//! Puts what the copies change into the program.

use crate::copies::body::{self, Change};
use crate::copies::simple::Simple;
use crate::copies::steps::Steps;
use crate::traits::Used;
use crate::tree::{Failure, Function, Program};
use crate::ty::FunctionType;

/// What changes in a program, in the order of its functions, tests, and implementations.
pub(super) struct Changed {
    /// The types of the copies.
    pub(super) types: Vec<FunctionType>,
    /// The functions that the implementations have now, where they are others.
    pub(super) of_implementations: Vec<Vec<Option<Used>>>,
    pub(super) of_functions: Vec<Vec<Change>>,
    pub(super) of_tests: Vec<Vec<Change>>,
    /// The failures of each test, and of `main`.
    pub(super) failures: Vec<Vec<Failure>>,
    pub(super) start: Vec<Vec<Failure>>,
}

impl Changed {
    /// Changes the program, which gets the copies `made`.
    pub(super) fn put(self, program: &mut Program, simple: &Simple, made: Vec<Function>) {
        let implementations = program.implementations.iter_mut();
        for (implementation, functions) in implementations.zip(self.of_implementations) {
            for (member, used) in implementation.functions.iter_mut().zip(functions) {
                member.used = used.unwrap_or_else(|| member.used.clone());
            }
        }
        for (function, changes) in program.functions.iter_mut().zip(self.of_functions) {
            body::apply(&mut function.body, changes);
            simple.change(&mut function.body);
        }
        let tests = program.tests.iter_mut().zip(self.of_tests);
        for ((test, changes), failures) in tests.zip(self.failures) {
            body::apply(&mut test.body, changes);
            simple.change(&mut test.body);
            test.failures = failures;
        }
        for (main, failures) in program.main.iter_mut().zip(self.start) {
            main.failures = failures;
        }

        let steps = Steps::of(&made);
        program.functions.extend(made);
        program.declared.functions.extend(self.types);
        for function in &mut program.functions {
            steps.change(&mut function.body);
            body::without_unused(&mut function.body);
        }
        for test in &mut program.tests {
            steps.change(&mut test.body);
            body::without_unused(&mut test.body);
        }
    }
}
