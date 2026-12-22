//! What a change in place says about the variables of its step.

/// What a target may keep for a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// Its value.
    Value,
    /// The place that its value was read from, a variable or a part of it, in a step that changes
    /// arrays in place (EXP-07). Nothing changes what it reads there while it is used, and only code
    /// that runs where it is written uses it. So a target that counts references can read the place
    /// each time and keep no second reference. For other targets it is a variable like any other.
    Place,
}
