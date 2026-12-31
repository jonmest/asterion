//! The stop signals that functions give back next to their value, and what is in their place.

/// The stop signal of a failure that no handler of the program catches (ARC-26). The value with it
/// is the text of the failure, which the runtime library writes before it ends `main` or the test.
pub const FAILED: u64 = 1;

/// The word in the place of a token (ARC-26), with the lowest bit set if the value that a stop
/// with the token carries is an object.
pub const TOKEN_MARK: u64 = 0x7a6b_0000_0000_0000;

/// The first word of a fiber of the runtime library, whose address is the stop signal of its
/// `handle` or task. It tells a fiber from a token.
pub const FIBER_MARK: u64 = 0x7a6c_0000_0000_0000;

/// The first word of the list of a `handle` whose clauses wait there with what they have left to do
/// (EFF-12), whose address is the stop signal of the `handle`. The lowest bit is as in a token.
pub const RESTS_MARK: u64 = 0x7a6d_0000_0000_0000;

/// The stop signal of a panic inside `catch_panic` (MOD-30), which leaves every function on the way
/// without running deferred code or clauses (MODE-26). The value with it is the text of the
/// message, or zero when a panic further out stops code that waits on a fiber: `catch_panic` passes
/// that one on and does not catch it. Tokens are addresses, and the signals of fibers and tasks
/// too, so none of them is 2.
pub const PANICKED: u64 = 2;
