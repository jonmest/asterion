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
    /// A call of a function, or its address, that says something else about what the function takes over than the
    /// function itself.
    TakesSomethingElse(FunctionId),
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
    /// A local without counts gives the object that it stands for to a local with counts.
    LentAsObject,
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
    /// A value is lent to code that runs, and was read from a cell that this code can change.
    LentFromCell {
        /// The local with the cell.
        cell: LocalId,
    },
    /// A cell goes to a place that is not marked as one, or the other way round. Then nobody would know that other
    /// code can change what is read there.
    CellUnmarked,
    /// A rule of its own is broken.
    Broken(Rule),
    /// A field is changed of an object that is no cell.
    SetFieldOfNoCell,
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

/// A rule that is checked apart from who owns each reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// The value of a stop is passed on a second time.
    StopPassedTwice,
    /// The value of a stop goes nowhere.
    StopLost,
    /// An array was taken out of its place, and the place is not filled again before somebody can see it.
    EmptyPlaceSeen,
    /// A handler of one effect, or of none that is known, is where that of another one belongs.
    OtherHandler,
    /// An operation takes a clause that a handler of its effect does not have.
    NoSuchClause,
    /// A handler goes where it could live on after the code that it handles.
    HandlerKept,
    /// A local is marked as kept by the caller, and its value may go earlier, or goes to somebody who needs a reference.
    NotKept,
    /// A number is where the code that gets it reads an object.
    NumberPassed,
    /// A call or a closure has fewer or more values than its function reads.
    OtherCount,
    /// A function gives other further words than it says, or a call does not take each of them once, right after it.
    FurtherCount,
    /// A further word is an object on one side and a number on the other.
    FurtherClass,
    /// A function gives further words, and somebody calls it who does not know that.
    FurtherUnseen,
    /// A function gives more words than a machine has registers for.
    FurtherMany,
}

impl Rule {
    fn text(self) -> &'static str {
        match self {
            Rule::StopPassedTwice => "it has the value of a stop, and passes it on a second time",
            Rule::StopLost => "it has the value of a stop, which is passed on to nobody here",
            Rule::EmptyPlaceSeen => {
                "an array is taken out of it, and other code can run or read it before it has one again"
            }
            Rule::OtherHandler => "it is not the handler of the effect that belongs here",
            Rule::NoSuchClause => "a handler of this effect has no such clause",
            Rule::HandlerKept => {
                "it has a handler without a count, and goes where it could live on"
            }
            Rule::NotKept => {
                "it has no count because the caller keeps its value, but this value may go earlier or needs a count here"
            }
            Rule::NumberPassed => {
                "it is a number, and the code that gets it takes it for an object, which would crash the program"
            }
            Rule::OtherCount => "it does not get as many values as its function takes",
            Rule::FurtherCount => {
                "the further words are not those that the function says, each given and taken once"
            }
            Rule::FurtherClass => {
                "it is a further word, and is an object for only one of the function and its caller"
            }
            Rule::FurtherUnseen => {
                "the function gives further words, and is called by somebody who cannot know that"
            }
            Rule::FurtherMany => {
                "the function gives more words than each machine has registers for"
            }
        }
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
            What::TakesSomethingElse(function) => {
                write!(formatter, "it does not say what f{} takes over", function.0)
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
            What::Broken(rule) => formatter.write_str(rule.text()),
            What::NoValue => formatter.write_str("it is used before it has a value"),
            What::MaybeNoValue(since) => write!(
                formatter,
                "it is used where only some ways give it a value (it last changed {since})"
            ),
            What::UsedAfterRelease(since) => write!(
                formatter,
                "it is used after it let go of its reference {since}"
            ),
            What::LentAsObject
            | What::UsedAfterBaseChanged { .. }
            | What::LentFromCell { .. }
            | What::CellUnmarked
            | What::CellFieldMismatch
            | What::LoopNotSettled
            | What::SetFieldOfNoCell => reuse(self, formatter),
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

/// The text of a mistake about what a value borrows from, or about a cell.
fn reuse(what: &What, formatter: &mut Formatter<'_>) -> fmt::Result {
    match what {
        What::LentAsObject => formatter.write_str(
            "it stands for an object without a reference of its own, and gives it to a local that needs one",
        ),
        What::CellFieldMismatch => {
            formatter.write_str("its class does not match the field of the cell")
        }
        What::LoopNotSettled => formatter.write_str("the ways through this loop do not settle"),
        What::UsedAfterBaseChanged { base, since } => write!(
            formatter,
            "it is used after the base {} it was read from changed {since}, which may have freed it",
            print::local(*base)
        ),
        What::LentFromCell { cell } => write!(
            formatter,
            "code runs here that has it without a reference of its own, and can change the cell {} that it was \
             read from, which would free it",
            print::local(*cell)
        ),
        What::CellUnmarked => formatter.write_str(
            "a cell and a place that is not marked as one meet here, so a change of the cell would go unnoticed",
        ),
        What::SetFieldOfNoCell => {
            formatter.write_str("it changes a field of an object that is no cell")
        }
        What::ReleaseWithoutValue
        | What::CountTooEarly
        | What::CountOfNumber
        | What::ReleaseNotOwned(_)
        | What::HandOverNotOwned(_)
        | What::LeftOwned { .. }
        | What::Overwritten { .. }
        | What::Unbalanced { .. }
        | What::Broken(_)
        | What::NoSuchLocal(_)
        | What::NoSuchFunction(_)
        | What::TakesSomethingElse(_)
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
    if let What::ReleaseWithoutValue = what {
        return formatter.write_str(
            "it lets go of a value that it does not have yet, which would crash the program",
        );
    }
    if let What::CountTooEarly = what {
        return formatter.write_str("a count is changed before counts are added");
    }
    if let What::CountOfNumber = what {
        return formatter.write_str("a count is changed of a local that holds no objects");
    }
    if let What::ReleaseNotOwned(since) = what {
        return write!(
            formatter,
            "it lets go of a reference that it does not own, so a count is one too low (it last \
             changed {since})"
        );
    }
    if let What::HandOverNotOwned(since) = what {
        return write!(
            formatter,
            "it hands over a reference that it does not own, so a count is one too low (it last \
             changed {since})"
        );
    }
    if let What::LeftOwned { owned, since } = what {
        return write!(
            formatter,
            "the function ends here while it still owns {} (it last changed {since}), so an \
             object is left alive",
            references(*owned)
        );
    }
    if let What::Overwritten { owned, since } = what {
        return write!(
            formatter,
            "it gets a new value while it still owns {} to the old one (it last changed \
             {since}), so an object is left alive",
            references(*owned)
        );
    }
    if let What::Unbalanced { one, other } = what {
        return write!(
            formatter,
            "ways meet here on which it owns a different number of references: {} on the way \
             on which it last changed {}, and {} on the way on which it last changed {}",
            one.count, one.since, other.count, other.since
        );
    }
    Ok(())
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
