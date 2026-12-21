//! What the check of MIR finds: a mistake of the compiler, with the function, the local, and the
//! statement where it shows, by its number in the printed form of the function.

use std::fmt::{self, Display, Formatter};

use asterion_mir::print;
use asterion_mir::{FunctionId, GlobalId, LabelId, LocalId, StaticId};

/// The number of a statement in the printed form of its function (`print.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place(pub u32);

/// A mistake that the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mistake {
    /// The function.
    pub function: FunctionId,
    /// Its name.
    pub name: String,
    /// The local that the mistake is about, if it is about one.
    pub local: Option<Named>,
    /// The statement where it shows, or `None` for the function as a whole.
    pub place: Option<Place>,
    /// What is wrong.
    pub what: What,
}

/// A local and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    /// The local.
    pub id: LocalId,
    /// Its name.
    pub name: String,
}

/// Where a local last changed on a way through the code: a statement, or the start of the
/// function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Since(pub Option<Place>);

/// What is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// A statement refers to a local that the function does not have.
    NoSuchLocal(LocalId),
    /// A call of a function that the program does not have.
    NoSuchFunction(FunctionId),
    /// A static object that the program does not have.
    NoSuchStatic(StaticId),
    /// A value outside of functions that the program does not have.
    NoSuchGlobal(GlobalId),
    /// `Break` or `Continue` with a label that is not around it.
    NoSuchLabel(LabelId),
    /// `Continue` with the label of a block that is not a loop.
    NotALoop(LabelId),
    /// Two loops or blocks with the same label.
    LabelTwice(LabelId),
    /// The local is a parameter twice.
    ParameterTwice,
    /// A parameter gets a value from `Let` or `Declare`.
    ParameterDefined,
    /// The local gets a value from `Let` or `Declare` a second time.
    DefinedTwice {
        /// The first time.
        first: Place,
    },
    /// The function ends without `Return` on a way.
    NoReturn,
    /// `Stopped` comes after no call that gives a stop signal.
    StoppedAfterNoCall,
    /// No `Stopped` checks the stop signal of the value, so a panic there would leave nothing to
    /// let go of what the function owns (MOD-30).
    UncheckedSignal,
    /// A number goes into a local that holds objects, where a `Drop` would take it for one.
    NumberAsObject,
    /// The local is used before it has a value.
    NoValue,
    /// `Drop` of a local that has no value yet.
    ReleaseWithoutValue,
    /// The local is used where it has a value on some ways but not on others.
    MaybeNoValue(Since),
    /// The local is used after it let go of its reference, or handed it over.
    UsedAfterRelease(Since),
    /// A borrowed local is used after the base it was read from changed.
    UsedAfterBaseChanged {
        /// The base local.
        base: LocalId,
        /// Where the base changed.
        since: Since,
    },
    /// A reuse check is on a local that does not hold objects.
    ReusableNotObject,
    /// A reuse check is on a borrowed parameter.
    ReusableParameter,
    /// A reuse check is on a local that does not own a reference at that point.
    ReusableNotOwned(Since),
    /// A field is changed without a reuse check of an owned object.
    SetFieldWithoutReusable,
    /// A field is changed under a reuse check that does not match it.
    SetFieldMismatch,
    /// A local is read after a field of its object was changed in place.
    UsedAfterInPlaceChange,
    /// The class of a value does not match the field of the cell it is written to.
    CellFieldMismatch,
    /// The ways through a loop do not settle after the check's number of rounds.
    LoopNotSettled,
    /// `Dup` or `Drop` before the counts are added.
    CountTooEarly,
    /// `Dup` or `Drop` of a local that never holds objects.
    CountOfNumber,
    /// `Drop` of a reference that the local does not own: a count one too low.
    ReleaseNotOwned(Since),
    /// The local hands over a reference that it does not own: a count one too low.
    HandOverNotOwned(Since),
    /// The function ends while the local still owns references: they are never let go of.
    LeftOwned {
        /// How many.
        owned: u32,
        /// Where the local last changed.
        since: Since,
    },
    /// The local gets a new value while it still owns references to the old one.
    Overwritten {
        /// How many.
        owned: u32,
        /// Where the local last changed.
        since: Since,
    },
    /// Two ways meet with different numbers of references owned by the local.
    Unbalanced {
        /// What one way owns.
        one: Owned,
        /// What the other way owns.
        other: Owned,
    },
}

/// How many references a local owns on a way, and where it last changed on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owned {
    /// How many.
    pub count: u32,
    /// Where.
    pub since: Since,
}

impl Display for Mistake {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "in f{} `{}`", self.function.0, self.name)?;
        if let Some(local) = &self.local {
            write!(
                formatter,
                ", local {} `{}`",
                print::local(local.id),
                local.name
            )?;
        }
        if let Some(Place(place)) = self.place {
            write!(formatter, ", statement {place}")?;
        }
        write!(formatter, ": {}", self.what)
    }
}

impl Display for What {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            What::NoSuchLocal(local) => {
                write!(formatter, "there is no local {}", print::local(*local))
            }
            What::NoSuchFunction(function) => {
                write!(formatter, "there is no function f{}", function.0)
            }
            What::NoSuchStatic(id) => write!(formatter, "there is no static object s{}", id.0),
            What::NoSuchGlobal(id) => write!(formatter, "there is no value g{}", id.0),
            What::NoSuchLabel(label) => {
                write!(formatter, "no loop or block '{} is around it", label.0)
            }
            What::NotALoop(label) => write!(formatter, "'{} is not a loop", label.0),
            What::LabelTwice(label) => write!(formatter, "the label '{} is there twice", label.0),
            What::ParameterTwice => formatter.write_str("it is a parameter twice"),
            What::ParameterDefined => formatter.write_str("a parameter gets a value"),
            What::DefinedTwice { first } => write!(
                formatter,
                "it gets a value a second time, first at statement {}",
                first.0
            ),
            What::NoReturn => formatter.write_str("a way through the function ends without return"),
            What::StoppedAfterNoCall => {
                formatter.write_str("it checks for a stop signal that no call before it gave")
            }
            What::UncheckedSignal => {
                formatter.write_str("no `Stopped` checks the stop signal that this value can give")
            }
            What::NumberAsObject => formatter.write_str(
                "it gets a number but holds objects, so letting go of it would crash the program",
            ),
            What::NoValue => formatter.write_str("it is used before it has a value"),
            What::MaybeNoValue(since) => write!(
                formatter,
                "it is used where only some ways give it a value (it last changed {since})"
            ),
            What::UsedAfterRelease(since) => write!(
                formatter,
                "it is used after it let go of its reference {since}"
            ),
            What::UsedAfterBaseChanged { .. }
            | What::UsedAfterInPlaceChange
            | What::CellFieldMismatch
            | What::LoopNotSettled
            | What::ReusableNotObject
            | What::ReusableParameter
            | What::ReusableNotOwned(_)
            | What::SetFieldWithoutReusable
            | What::SetFieldMismatch => reuse(self, formatter),
            What::ReleaseWithoutValue
            | What::CountTooEarly
            | What::CountOfNumber
            | What::ReleaseNotOwned(_)
            | What::HandOverNotOwned(_)
            | What::LeftOwned { .. }
            | What::Overwritten { .. }
            | What::Unbalanced { .. } => counts(self, formatter),
        }
    }
}

/// The text of a mistake in the counts.
fn reuse(what: &What, formatter: &mut Formatter<'_>) -> fmt::Result {
    match what {
        What::UsedAfterInPlaceChange => {
            formatter.write_str("it is read after a field of its object changed in place")
        }
        What::CellFieldMismatch => {
            formatter.write_str("its class does not match the field of the cell")
        }
        What::LoopNotSettled => formatter.write_str("the ways through this loop do not settle"),
        What::UsedAfterBaseChanged { base, since } => write!(
            formatter,
            "it is used after the base {} it was read from changed {since}, which may have freed it",
            print::local(*base)
        ),
        What::ReusableNotObject => {
            formatter.write_str("it is checked for reuse but does not hold objects")
        }
        What::ReusableParameter => {
            formatter.write_str("it is checked for reuse but is a borrowed parameter")
        }
        What::ReusableNotOwned(since) => write!(
            formatter,
            "it is checked for reuse but does not own a reference (it last changed {since})"
        ),
        What::SetFieldWithoutReusable => formatter
            .write_str("it changes a field of an object that is not under a matching reuse check"),
        What::SetFieldMismatch => {
            formatter.write_str("its reuse check does not match the object, shape, or mask")
        }
        What::ReleaseWithoutValue
        | What::CountTooEarly
        | What::CountOfNumber
        | What::ReleaseNotOwned(_)
        | What::HandOverNotOwned(_)
        | What::LeftOwned { .. }
        | What::Overwritten { .. }
        | What::Unbalanced { .. }
        | What::NoSuchLocal(_)
        | What::NoSuchFunction(_)
        | What::NoSuchStatic(_)
        | What::NoSuchGlobal(_)
        | What::NoSuchLabel(_)
        | What::NotALoop(_)
        | What::LabelTwice(_)
        | What::ParameterTwice
        | What::ParameterDefined
        | What::DefinedTwice { .. }
        | What::NoReturn
        | What::StoppedAfterNoCall
        | What::UncheckedSignal
        | What::NumberAsObject
        | What::NoValue
        | What::MaybeNoValue(_)
        | What::UsedAfterRelease(_) => Ok(()),
    }
}

/// The text of a mistake in the counts.
fn counts(what: &What, formatter: &mut Formatter<'_>) -> fmt::Result {
    match what {
        What::ReleaseWithoutValue => formatter.write_str(
            "it lets go of a value that it does not have yet, which would crash the program",
        ),
        What::CountTooEarly => formatter.write_str("a count is changed before counts are added"),
        What::CountOfNumber => {
            formatter.write_str("a count is changed of a local that holds no objects")
        }
        What::ReleaseNotOwned(since) => write!(
            formatter,
            "it lets go of a reference that it does not own, so a count is one too low (it last \
             changed {since})"
        ),
        What::HandOverNotOwned(since) => write!(
            formatter,
            "it hands over a reference that it does not own, so a count is one too low (it last \
             changed {since})"
        ),
        What::LeftOwned { owned, since } => write!(
            formatter,
            "the function ends here while it still owns {} (it last changed {since}), so an \
             object is left alive",
            references(*owned)
        ),
        What::Overwritten { owned, since } => write!(
            formatter,
            "it gets a new value while it still owns {} to the old one (it last changed \
             {since}), so an object is left alive",
            references(*owned)
        ),
        What::Unbalanced { one, other } => write!(
            formatter,
            "ways meet here on which it owns a different number of references: {} on the way \
             on which it last changed {}, and {} on the way on which it last changed {}",
            one.count, one.since, other.count, other.since
        ),
        What::UsedAfterBaseChanged { .. }
        | What::UsedAfterInPlaceChange
        | What::CellFieldMismatch
        | What::LoopNotSettled
        | What::ReusableNotObject
        | What::ReusableParameter
        | What::ReusableNotOwned(_)
        | What::SetFieldWithoutReusable
        | What::SetFieldMismatch
        | What::NoSuchLocal(_)
        | What::NoSuchFunction(_)
        | What::NoSuchStatic(_)
        | What::NoSuchGlobal(_)
        | What::NoSuchLabel(_)
        | What::NotALoop(_)
        | What::LabelTwice(_)
        | What::ParameterTwice
        | What::ParameterDefined
        | What::DefinedTwice { .. }
        | What::NoReturn
        | What::StoppedAfterNoCall
        | What::UncheckedSignal
        | What::NumberAsObject
        | What::NoValue
        | What::MaybeNoValue(_)
        | What::UsedAfterRelease(_) => Ok(()),
    }
}

impl Display for Since {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(Place(place)) => write!(formatter, "at statement {place}"),
            None => formatter.write_str("at the start"),
        }
    }
}

fn references(count: u32) -> String {
    if count == 1 {
        "1 reference".to_owned()
    } else {
        format!("{count} references")
    }
}
