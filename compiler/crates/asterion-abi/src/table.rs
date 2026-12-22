//! The type of the functions in the list of [`with_runtime_functions`](crate::with_runtime_functions),
//! and what is known of each.

/// What a function of the runtime library gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    /// Nothing.
    Nothing,
    /// One word.
    Word,
    /// A value and a stop signal, in two registers.
    Pair,
    /// A panic. Without `catch_panic` around it, it ends the program and never returns. Inside
    /// `catch_panic` it gives back the message, as new text, which the caller passes on with the
    /// stop signal [`PANICKED`](crate::PANICKED) (MOD-30).
    Panic,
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

crate::with_runtime_functions!(declare);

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
        assert_eq!(RuntimeFunction::Panic.returns(), Returns::Panic);
    }
}
