//! The code of a function where a call knows its types.

use crate::copies::within::{Implementations, Outside, Within};
use crate::traits::{Implementation, Need, Used};
use crate::tree::{Body, Function};

/// The function or test that the code of another function comes into.
pub(crate) struct Inside<'program> {
    all: Implementations<'program>,
    names: &'program [String],
    needs: &'program [Need],
}

impl<'program> Inside<'program> {
    /// A function with these type parameters and needs, which a test has not.
    pub(crate) fn new(
        implementations: &'program [Implementation],
        names: &'program [String],
        needs: &'program [Need],
    ) -> Self {
        let mut all = Implementations::default();
        for implementation in implementations {
            all.insert(implementation.id, implementation);
        }
        Self { all, names, needs }
    }

    /// The code of a function as this use of it means it. `None` if Core cannot say one of its types here.
    pub(crate) fn body_of(&self, function: &Function, used: &Used) -> Option<Body> {
        let within = Within {
            names: &function.type_parameters,
            types: &used.types,
            needs: &function.needs,
            evidence: &used.evidence,
            outside: Some(Outside {
                names: self.names,
                needs: self.needs,
            }),
            ..Within::nothing(&self.all)
        };
        within.body(&function.body)
    }
}
