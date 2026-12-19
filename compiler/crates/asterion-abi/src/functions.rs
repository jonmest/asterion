//! The functions of the runtime library that compiled code calls.
//!
//! All parameters and results are words. A function borrows an argument unless its description says
//! that it takes it: then the caller gives up its reference. A result that is an object is new: the
//! caller owns it.
//!
//! To add a function, add one line to the list in [`with_runtime_functions`], and write the function
//! with the same name and the same number of parameters in `exports.rs` of the runtime library. The
//! runtime library does not compile until both agree.

/// Calls the macro `$then` with the list of all functions of the runtime library, in the order of
/// their table. Each line is `fn name(parameters) -> result = Variant;`, where the result is
/// `Nothing`, `Word`, `Pair` (a value and a stop signal), or `Never`.
#[macro_export]
macro_rules! with_runtime_functions {
    ($then:ident) => {
        $then! {
            /// Reserves memory for an object of `bytes` bytes, and counts it as alive. The caller
            /// fills in all of its words.
            fn ast_alloc(bytes) -> Word = Alloc;
            /// Lets go of a reference to an object whose count is not above one: frees it if this
            /// was the last reference, and then lets go of its fields. Takes the object.
            fn ast_release(object) -> Nothing = Release;
            /// Adds a reference to an object that is shared between tasks.
            fn ast_retain_shared(object) -> Nothing = RetainShared;
            /// Makes an object and everything that it holds static: they are never freed, and no
            /// longer count as alive. Used for the values outside of functions (PRG-04).
            fn ast_make_static(object) -> Nothing = MakeStatic;
            /// The handler for the effect with the key, among the handlers that a function got.
            fn ast_handler(handlers, key) -> Word = Handler;
            /// Writes text and a line break to standard output.
            fn ast_print_line(text) -> Nothing = PrintLine;
            /// Writes text to standard output.
            fn ast_print(text) -> Nothing = Print;
            /// Stops the program with a message (EXP-34).
            fn ast_panic(message) -> Never = Panic;
            /// Stops the program because a result does not fit its type (TYP-43). `number` is the
            /// code of the type, and `place` is text or zero.
            fn ast_overflow(number, place) -> Never = Overflow;
            /// Stops the program because of a division by zero (TYP-44). `place` is text or zero.
            fn ast_division_by_zero(place) -> Never = DivisionByZero;
            /// Stops the program because an array has no element at a position (EXP-42).
            fn ast_no_element(position, length) -> Never = NoElement;
            /// Two texts after each other, as new text.
            fn ast_text_join(left, right) -> Word = TextJoin;
            /// The text of a whole number of the type `number` (TYP-50).
            fn ast_integer_text(value, number) -> Word = IntegerText;
            /// The text of a floating-point number of the type `number`, given by its bits (TYP-50).
            fn ast_float_text(bits, number) -> Word = FloatText;
            /// The text of a Unicode scalar value.
            fn ast_char_text(code) -> Word = CharText;
            /// One if two texts are the same, otherwise zero (TYP-49).
            fn ast_text_equal(left, right) -> Word = TextEqual;
            /// Minus one, zero, or one, as the left text comes before, is the same as, or comes after
            /// the right one (TYP-49).
            fn ast_text_compare(left, right) -> Word = TextCompare;
            /// A new array with `length` elements that the caller fills in. `objects` is one if the
            /// elements are objects.
            fn ast_array_new(length, objects) -> Word = ArrayNew;
            /// The remainder of two floating-point numbers of the type `number`, given by their
            /// bits, with the sign of the left one (TYP-47).
            fn ast_float_remainder(left, right, number) -> Word = FloatRemainder;
            /// One if a part appears in the text, otherwise zero. An empty part does.
            fn ast_text_contains(text, part) -> Word = TextContains;
            /// One if the text begins with a part, otherwise zero.
            fn ast_text_starts_with(text, part) -> Word = TextStartsWith;
            /// One if the text ends with a part, otherwise zero.
            fn ast_text_ends_with(text, part) -> Word = TextEndsWith;
            /// The text with every part, which is not empty, changed to another text, from the
            /// left, as new text.
            fn ast_text_replace(text, part, by) -> Word = TextReplace;
            /// Text as it is written in code: in quotes, and with escapes (TYP-50).
            fn ast_quote(text) -> Word = Quote;
            /// A character as it is written in code, in single quotes (TYP-50).
            fn ast_quote_character(code) -> Word = QuoteCharacter;
        }
    };
}

/// What a function of the runtime library gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    /// Nothing.
    Nothing,
    /// One word.
    Word,
    /// A value and a stop signal, in two registers.
    Pair,
    /// It never returns.
    Never,
}

/// Counts names.
macro_rules! count {
    () => { 0usize };
    ($head:ident $($tail:ident)*) => { 1usize + count!($($tail)*) };
}

/// Declares [`RuntimeFunction`] from the list.
macro_rules! declare {
    ($($(#[$meta:meta])* fn $name:ident($($parameter:ident),*) -> $returns:ident = $variant:ident;)*) => {
        /// A function of the runtime library.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum RuntimeFunction {
            $($(#[$meta])* $variant,)*
        }

        impl RuntimeFunction {
            /// All functions, in the order of the table that the code calls them through.
            pub const ALL: &'static [RuntimeFunction] = &[$(RuntimeFunction::$variant,)*];

            /// Its name in the runtime library.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self {
                    $(RuntimeFunction::$variant => stringify!($name),)*
                }
            }

            /// How many words it takes.
            #[must_use]
            pub fn parameters(self) -> usize {
                match self {
                    $(RuntimeFunction::$variant => count!($($parameter)*),)*
                }
            }

            /// What it gives back.
            #[must_use]
            pub fn returns(self) -> Returns {
                match self {
                    $(RuntimeFunction::$variant => Returns::$returns,)*
                }
            }
        }
    };
}

with_runtime_functions!(declare);

impl RuntimeFunction {
    /// Its position in the table.
    #[must_use]
    pub fn index(self) -> usize {
        let position = RuntimeFunction::ALL.iter().position(|other| *other == self);
        position.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::{Returns, RuntimeFunction};

    #[test]
    fn functions_know_their_place_and_signature() {
        let join = RuntimeFunction::TextJoin;
        assert_eq!(RuntimeFunction::ALL.get(join.index()), Some(&join));
        assert_eq!(join.name(), "ast_text_join");
        assert_eq!(join.parameters(), 2);
        assert_eq!(join.returns(), Returns::Word);
        assert_eq!(RuntimeFunction::Panic.returns(), Returns::Never);
    }
}
