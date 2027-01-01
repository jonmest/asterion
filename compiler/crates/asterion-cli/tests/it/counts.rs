//! What is counted on the native target: references, and that each check finds a wrong one; what programs do not
//! make; how often they copy a text; and the calls of the system.

#[cfg(target_os = "linux")]
mod addresses;
#[cfg(target_os = "linux")]
mod calls;
mod chains;
mod closures;
mod copies;
mod lent;
mod looked_at;
mod served;
mod slips;
mod steps;
mod unread;
mod waste;
