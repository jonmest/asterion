//! Tests of the reference counts and of the check of MIR, on small functions written by hand. The
//! printed form of MIR (`print.rs`) shows what the counts added.

#[cfg(test)]
mod counts;
#[cfg(test)]
mod loops;
#[cfg(test)]
mod mir;
#[cfg(test)]
mod panics;
#[cfg(test)]
mod print;
#[cfg(test)]
mod release;
#[cfg(test)]
mod stops;
#[cfg(test)]
mod verify;
