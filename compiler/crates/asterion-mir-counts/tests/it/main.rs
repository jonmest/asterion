//! Tests of the reference counts and of the check of MIR, on small functions written by hand. The
//! printed form of MIR shows what the counts added.

#[cfg(test)]
mod blocks;
#[cfg(test)]
mod borrowed;
mod cells;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod long;
#[cfg(test)]
mod mir;
#[cfg(test)]
mod panics;
#[cfg(test)]
mod release;
#[cfg(test)]
mod rules;
#[cfg(test)]
mod simplify;
#[cfg(test)]
mod stops;
#[cfg(test)]
mod verify;
