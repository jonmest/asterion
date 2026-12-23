//! Which groups of language features a random program may use.

/// A combination of the feature groups that a program may use. Group A is always present.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Features {
    /// Group A only.
    A,
    /// Groups A and B.
    Ab,
    /// Groups A and C.
    Ac,
    /// Groups A to C.
    Abc,
    /// Groups A to D.
    Abcd,
    /// Groups A, B, C, and E.
    Abce,
    /// Groups A to E.
    Abcde,
    /// Groups A to D and F.
    Abcdf,
    /// Groups A to F.
    Abcdef,
}

impl Features {
    /// Chooses the groups for a seed. Four of every nine seeds stay inside groups A to C.
    pub(crate) fn for_seed(seed: u64) -> Self {
        match seed % 9 {
            0 => Self::A,
            1 => Self::Ab,
            2 => Self::Ac,
            3 => Self::Abc,
            4 => Self::Abcd,
            5 => Self::Abce,
            6 => Self::Abcde,
            7 => Self::Abcdf,
            _ => Self::Abcdef,
        }
    }

    /// Group B: record types, sum types, and matches on them.
    pub(crate) fn records_and_sums(self) -> bool {
        matches!(
            self,
            Self::Ab
                | Self::Abc
                | Self::Abcd
                | Self::Abce
                | Self::Abcde
                | Self::Abcdf
                | Self::Abcdef
        )
    }

    /// Group C: closures, mutable locals, and loops.
    pub(crate) fn closures_and_loops(self) -> bool {
        !matches!(self, Self::A | Self::Ab)
    }

    /// Group D: lists, arrays, their functions, and `for`.
    pub(crate) fn lists_and_arrays(self) -> bool {
        matches!(self, Self::Abcd | Self::Abcde | Self::Abcdf | Self::Abcdef)
    }

    /// Group E: `Option`, `Result`, and `Fail` with `attempt`.
    pub(crate) fn options_and_fail(self) -> bool {
        matches!(self, Self::Abce | Self::Abcde | Self::Abcdef)
    }

    /// Group F: a generic function with a trait bound.
    pub(crate) fn generic_bound(self) -> bool {
        matches!(self, Self::Abcdf | Self::Abcdef)
    }
}
