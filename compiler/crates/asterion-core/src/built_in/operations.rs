//! The groups of functions that every target has itself.

/// An arithmetic operation whose result can go around at the ends of its type (TYP-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrappingOperation {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
}

impl WrappingOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::Add, Self::Subtract, Self::Multiply];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
        }
    }
}

/// An operation on the bits of a whole number (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOperation {
    /// And.
    And,
    /// Or.
    Or,
    /// Exclusive or.
    Xor,
    /// Shift to the left.
    ShiftLeft,
    /// Shift to the right.
    ShiftRight,
}

impl BitOperation {
    /// All of them.
    pub(super) const ALL: [Self; 5] = [
        Self::And,
        Self::Or,
        Self::Xor,
        Self::ShiftLeft,
        Self::ShiftRight,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::And => "bit_and",
            Self::Or => "bit_or",
            Self::Xor => "bit_xor",
            Self::ShiftLeft => "shift_left",
            Self::ShiftRight => "shift_right",
        }
    }
}

/// An operation on floating-point numbers (TYP-47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatOperation {
    /// The square root.
    Sqrt,
    /// A number raised to a power.
    Pow,
    /// The number without its sign.
    Abs,
    /// The largest whole number not above it.
    Floor,
    /// The smallest whole number not below it.
    Ceil,
    /// The number without its fraction.
    Trunc,
    /// The nearest whole number, with a half going away from zero.
    Round,
    /// Whether it is `NaN`.
    IsNan,
    /// Whether it is finite, which is neither infinite nor `NaN`.
    IsFinite,
    /// The sine of an angle in radians.
    Sin,
    /// The cosine of an angle in radians.
    Cos,
    /// The tangent of an angle in radians.
    Tan,
    /// `e` raised to it.
    Exp,
    /// Its natural logarithm.
    Ln,
    /// Its logarithm to the base 2.
    Log2,
    /// Its logarithm to the base 10.
    Log10,
    /// The angle in radians with this sine.
    Asin,
    /// The angle in radians with this cosine.
    Acos,
    /// The angle in radians with this tangent.
    Atan,
    /// The angle in radians from the first axis to a point, whose second coordinate comes first.
    Atan2,
    /// The length of the longest side of a triangle with a right angle, from its other two.
    Hypot,
    /// The bits of the number, as an unsigned whole number of the same size (TYP-48).
    ToBits,
    /// The number with these bits (TYP-48).
    FromBits,
}

impl FloatOperation {
    /// All of them.
    pub(super) const ALL: [Self; 23] = [
        Self::Sqrt,
        Self::Pow,
        Self::Abs,
        Self::Floor,
        Self::Ceil,
        Self::Trunc,
        Self::Round,
        Self::IsNan,
        Self::IsFinite,
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Exp,
        Self::Ln,
        Self::Log2,
        Self::Log10,
        Self::Asin,
        Self::Acos,
        Self::Atan,
        Self::Atan2,
        Self::Hypot,
        Self::ToBits,
        Self::FromBits,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Sqrt => "sqrt",
            Self::Pow => "pow",
            Self::Abs => "abs",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Trunc => "trunc",
            Self::Round => "round",
            Self::IsNan => "is_nan",
            Self::IsFinite => "is_finite",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Exp => "exp",
            Self::Ln => "ln",
            Self::Log2 => "log2",
            Self::Log10 => "log10",
            Self::Asin => "asin",
            Self::Acos => "acos",
            Self::Atan => "atan",
            Self::Atan2 => "atan2",
            Self::Hypot => "hypot",
            Self::ToBits => "to_bits",
            Self::FromBits => "from_bits",
        }
    }
}

/// A function of text (TYP-49). Text is a row of Unicode scalar values, and a part of it is
/// found where the same values follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOperation {
    /// Whether a part appears in the text. An empty part does.
    Contains,
    /// Whether the text begins with a part.
    StartsWith,
    /// Whether the text ends with a part.
    EndsWith,
    /// Where a part first appears in the text, or -1. Only the library uses it (TYP-49).
    Find,
    /// Where a part last appears in the text, or -1. Only the library uses it (TYP-49).
    RFind,
    /// The pieces between a separator that is not empty, from the left, as an array.
    Split,
    /// An array with the two pieces around the first separator, which is not empty, or with only
    /// the text if it has no separator.
    SplitFirst,
    /// The same around the last separator (TYP-92).
    SplitLast,
    /// The lines as an array. A line ends with `\n` or `\r\n`, and the last one can end with the
    /// text.
    Lines,
    /// The pieces between white space as an array, without empty ones. White space is what Unicode
    /// calls so (TYP-92).
    Words,
    /// The text without white space at the start.
    TrimStart,
    /// The same for the end.
    TrimEnd,
    /// The text without white space at both ends.
    Trim,
    /// The text with every part that is not empty changed to another text, from the left.
    Replace,
    /// The texts of an array with a separator between them.
    Join,
    /// The text a number of times, which is a `usize`.
    Repeat,
    /// The text in capital letters, by the rules of Unicode that do not depend on a language (TYP-62).
    ToUpper,
    /// The text in small letters, by the rules of Unicode that do not depend on a language (TYP-62).
    ToLower,
    /// How many Unicode scalar values the text has, as a `usize` (TYP-62).
    CharCount,
    /// The first few Unicode scalar values of the text, as text (TYP-62).
    Take,
    /// The text without its first few Unicode scalar values (TYP-62).
    Skip,
    /// The text with a character added at the start until it has a number of characters (TYP-62).
    PadStart,
    /// The same for the end (TYP-62).
    PadEnd,
    /// The text with its first units removed, as many as `start` has, where the text starts with
    /// `start` (TYP-62).
    WithoutStart,
    /// The text with its last units removed, as many as `end` has, where the text ends with `end`
    /// (TYP-62).
    WithoutEnd,
    /// The text with the escapes that a string of JSON needs, or the text itself if it needs none
    /// (TYP-26).
    JsonEscaped,
    /// How many units the text has, as a `usize`. A unit is what the target keeps text in: a byte of
    /// UTF-8, or 16 bits of UTF-16. A character below 128 is one unit with the same number on both,
    /// and no unit of another character is below 128. So a reader that cuts text only beside such
    /// characters does the same on both. Only the library uses units (PRG-140).
    Units,
    /// The unit at a position as a `u32`, and the largest `u32` from the end on (PRG-140).
    Unit,
    /// The text between two positions in units (PRG-140).
    Part,
    /// The first position from a position on whose unit is one of the marks in a text, which are
    /// below 128, or is below the space, or else the end (PRG-140).
    Until,
    /// Whether another text stands at a position (PRG-140).
    StandsAt,
}

impl TextOperation {
    /// All of them.
    pub(super) const ALL: [Self; 31] = [
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
        Self::Find,
        Self::RFind,
        Self::Split,
        Self::SplitFirst,
        Self::SplitLast,
        Self::Lines,
        Self::Words,
        Self::TrimStart,
        Self::TrimEnd,
        Self::Trim,
        Self::Replace,
        Self::Join,
        Self::Repeat,
        Self::ToUpper,
        Self::ToLower,
        Self::CharCount,
        Self::Take,
        Self::Skip,
        Self::PadStart,
        Self::PadEnd,
        Self::WithoutStart,
        Self::WithoutEnd,
        Self::JsonEscaped,
        Self::Units,
        Self::Unit,
        Self::Part,
        Self::Until,
        Self::StandsAt,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Contains => "text_contains",
            Self::StartsWith => "text_starts_with",
            Self::EndsWith => "text_ends_with",
            Self::Find => "text_find",
            Self::RFind => "text_rfind",
            Self::Split => "text_split",
            Self::SplitFirst => "text_split_first",
            Self::SplitLast => "text_split_last",
            Self::Lines => "text_lines",
            Self::Words => "text_words",
            Self::TrimStart => "text_trim_start",
            Self::TrimEnd => "text_trim_end",
            Self::Trim => "text_trim",
            Self::Replace => "text_replace",
            Self::Join => "text_join",
            Self::Repeat => "text_repeat",
            Self::ToUpper => "text_to_upper",
            Self::ToLower => "text_to_lower",
            Self::CharCount => "text_char_count",
            Self::Take => "text_take",
            Self::Skip => "text_skip",
            Self::PadStart => "text_pad_start",
            Self::PadEnd => "text_pad_end",
            Self::WithoutStart => "text_without_start",
            Self::WithoutEnd => "text_without_end",
            Self::JsonEscaped => "text_json_escaped",
            Self::Units => "text_units",
            Self::Unit => "text_unit",
            Self::Part => "text_part",
            Self::Until => "text_until",
            Self::StandsAt => "text_stands_at",
        }
    }
}

/// A runtime function for tasks, scopes, time limits, locks, channels, publishers, and simulation
/// (EFF-21, EFF-23, EFF-24, EFF-36, EFF-46, EFF-47, EFF-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsyncOperation {
    /// Runs a body with a new scope and waits for all of its tasks.
    Scope,
    /// Starts a task in a scope and returns its handle.
    Spawn,
    /// Waits for a task and returns its result.
    Wait,
    /// Asks a task to stop.
    Cancel,
    /// Stops a cancelled task and lets other tasks run.
    Check,
    /// Runs a body with a time limit.
    Timeout,
    /// Runs waiting code to the end with a deterministic clock.
    Simulate,
    /// A number by chance, which is always the largest one where a test handles `Async`.
    Chance,
    /// Makes a lock that lets some tasks at a time run code under it.
    Lock,
    /// Waits for a place of a lock, and runs a body with it.
    Locked,
    /// Runs a body with a place of a lock if there is one now.
    LockedNow,
    /// Makes a channel in a scope.
    Channel,
    /// Makes a channel for the answer to what goes into another one.
    Answer,
    /// Puts a value into a channel, and waits while it is full.
    Send,
    /// Takes a value out of a channel, and waits while it is empty.
    Receive,
    /// Closes a channel.
    Close,
    /// Puts a value into a channel if there is room, without waiting.
    TrySend,
    /// Makes a publisher in a scope.
    Publisher,
    /// Makes a channel that gets what a publisher publishes.
    Subscribe,
    /// Puts a value into the channel of every subscriber that has room, and drops the others.
    Publish,
    /// Counts the subscribers of a publisher.
    Subscribers,
    /// How long the simulation around the code has run.
    Elapsed,
}

impl AsyncOperation {
    /// All of them.
    pub(super) const ALL: [Self; 22] = [
        Self::Scope,
        Self::Spawn,
        Self::Wait,
        Self::Cancel,
        Self::Check,
        Self::Timeout,
        Self::Simulate,
        Self::Chance,
        Self::Lock,
        Self::Locked,
        Self::LockedNow,
        Self::Channel,
        Self::Answer,
        Self::Send,
        Self::Receive,
        Self::Close,
        Self::TrySend,
        Self::Publisher,
        Self::Subscribe,
        Self::Publish,
        Self::Subscribers,
        Self::Elapsed,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Scope => "async_scope",
            Self::Spawn => "async_spawn",
            Self::Wait => "async_wait",
            Self::Cancel => "async_cancel",
            Self::Check => "async_check",
            Self::Timeout => "async_timeout",
            Self::Simulate => "async_simulate",
            Self::Lock => "async_lock",
            Self::Chance => "async_chance",
            Self::Locked => "async_locked",
            Self::LockedNow => "async_locked_now",
            Self::Channel => "async_channel",
            Self::Answer => "async_answer",
            Self::Send => "async_send",
            Self::Receive => "async_receive",
            Self::Close => "async_close",
            Self::TrySend => "async_try_send",
            Self::Publisher => "async_publisher",
            Self::Subscribe => "async_subscribe",
            Self::Publish => "async_publish",
            Self::Subscribers => "async_subscribers",
            Self::Elapsed => "async_elapsed",
        }
    }
}

/// A function of `std/text/regex` (PRG-51).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegexOperation {
    /// Whether a pattern is valid, or what is wrong with it.
    Valid,
    /// Whether a part of a text fits a pattern.
    IsMatch,
    /// The matches of a pattern, up to a number of them: a pair of the character offsets of their
    /// groups, or -1, and the texts between the matches and in the groups.
    Matches,
    /// The names of the capture groups of a pattern.
    GroupNames,
}

impl RegexOperation {
    /// All of them.
    pub(super) const ALL: [Self; 4] = [Self::Valid, Self::IsMatch, Self::Matches, Self::GroupNames];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Valid => "regex_valid",
            Self::IsMatch => "regex_is_match",
            Self::Matches => "regex_matches",
            Self::GroupNames => "regex_group_names",
        }
    }
}

/// A function that runs code of the program, with the handlers of whoever calls it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOperation {
    /// Calls the request function of a web server, catching a failure and giving a 500 answer.
    HttpCallHandler,
    /// Calls the function of a server of gRPC that answers a call. A panic ends only that call (PRG-237).
    GrpcCallHandler,
    /// Runs a function and gives the message of the panic that ends it, if it panics (MOD-30).
    CatchPanic,
    /// Runs a function of a test with `Async`, `Clock`, and `Postgres` of the system (PRG-224).
    WithSystem,
}

impl RunOperation {
    /// All of them.
    pub(super) const ALL: [Self; 4] = [
        Self::HttpCallHandler,
        Self::GrpcCallHandler,
        Self::CatchPanic,
        Self::WithSystem,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::HttpCallHandler => "http_call_handler",
            Self::GrpcCallHandler => "grpc_call_handler",
            Self::CatchPanic => "catch_panic",
            Self::WithSystem => "with_system",
        }
    }
}
