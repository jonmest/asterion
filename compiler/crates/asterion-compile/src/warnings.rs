//! Warnings about code that is valid but probably wrong or slow (ARC-21, EXP-07, MOD-40, TYP-65).

pub(crate) mod copies;
pub(crate) mod outside;
pub(crate) mod parts;
pub(crate) mod tasks;
pub(crate) mod unreached;
pub(crate) mod unused;
