//! What each local holds while the reuse pass follows the ways through a function (ARC-14).

use asterion_mir::{Class, Function, LocalId, Shared};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Held {
    Nothing,
    Borrowed,
    Owned(u32),
    Released,
    Mixed,
}

impl Held {
    pub(crate) fn owned(self) -> bool {
        matches!(self, Held::Owned(_))
    }
}

fn counted(function: &Function, local: LocalId) -> bool {
    usize::try_from(local.0)
        .ok()
        .and_then(|position| function.locals.get(position))
        .is_some_and(|local| local.class.is_counted())
}

fn class(function: &Function, local: LocalId) -> Option<Class> {
    usize::try_from(local.0)
        .ok()
        .and_then(|position| function.locals.get(position))
        .map(|local| local.class)
}

pub(crate) fn new_value(function: &Function, local: LocalId) -> Held {
    if counted(function, local) {
        Held::Owned(1)
    } else {
        Held::Borrowed
    }
}

pub(crate) fn give(flow: &mut Shared<Held>, function: &Function, local: LocalId, held: Held) {
    if class(function, local).is_some()
        && let Ok(position) = usize::try_from(local.0)
        && let Some(slot) = flow.get_mut(position)
    {
        *slot = held;
    }
}

pub(crate) fn hand_over(flow: &mut Shared<Held>, function: &Function, local: LocalId) {
    if !counted(function, local) {
        return;
    }
    if let Ok(position) = usize::try_from(local.0)
        && let Some(slot) = flow.get_mut(position)
        && let Held::Owned(count) = *slot
    {
        *slot = if count > 1 {
            Held::Owned(count - 1)
        } else {
            Held::Released
        };
    }
}

pub(crate) fn dup(flow: &mut Shared<Held>, function: &Function, local: LocalId) {
    if !counted(function, local) {
        return;
    }
    if let Ok(position) = usize::try_from(local.0)
        && let Some(slot) = flow.get_mut(position)
    {
        *slot = match *slot {
            Held::Borrowed => Held::Owned(1),
            Held::Owned(count) => Held::Owned(count.saturating_add(1)),
            held @ (Held::Nothing | Held::Released | Held::Mixed) => held,
        };
    }
}

pub(crate) fn drop_local(flow: &mut Shared<Held>, function: &Function, local: LocalId) {
    if !counted(function, local) {
        return;
    }
    if let Ok(position) = usize::try_from(local.0)
        && let Some(slot) = flow.get_mut(position)
    {
        *slot = match *slot {
            Held::Owned(count) if count > 1 => Held::Owned(count - 1),
            Held::Owned(_) => Held::Released,
            held @ (Held::Nothing | Held::Borrowed | Held::Released | Held::Mixed) => held,
        };
    }
}
