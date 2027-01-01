//! Local facts about whole numbers, which let a check that cannot fail be left out.

mod bounds;
mod family;
mod interval;
mod key;
mod leaving;
mod loops;
mod numbers;
mod relations;
mod safety;
mod walk;

pub(crate) use self::family::{Family, family, fills_word, wide_unsigned_product};
pub(crate) use self::interval::always_fits;
pub(crate) use self::key::Truth;
pub(crate) use self::safety::{Safety, SafetyEntry};
pub(crate) use self::walk::analyze;
