//! Stacks of their own for the runtime library of the native target: fibers for the code of a
//! `handle` that goes on after `resume` and for tasks, their memory with a guard area, the signal
//! handler that turns a full stack into a panic, and the calls of compiled code.

pub mod calls;
pub mod fiber_stack;
pub mod fibers;
pub mod frames;
pub mod stack;
