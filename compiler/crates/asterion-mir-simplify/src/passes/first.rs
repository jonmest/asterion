//! What has to happen before something changes in place: reading what is still needed, and letting a value leave its map.

pub(crate) mod early;
pub(crate) mod emptied;
pub(crate) mod taken;
