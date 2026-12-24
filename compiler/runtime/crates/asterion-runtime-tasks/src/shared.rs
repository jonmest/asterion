//! What tasks share: channels and publishers, locks, and the turns of handlers that tasks share.

pub(crate) mod channels;
pub(crate) mod kept;
pub(crate) mod locking;
pub(crate) mod locks;
pub(crate) mod publishers;
pub(crate) mod turns;
