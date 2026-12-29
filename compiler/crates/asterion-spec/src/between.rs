//! The modules of the standard library that belong to two others.

use crate::library::paths;

/// A module that only says what two others have to do with each other, such as how a date is
/// written into JSON. No module imports it: a program gets it if it has both of the others, so none
/// of these two brings the other one along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Between {
    /// Its path.
    pub module: &'static str,
    /// The two others.
    pub of: [&'static str; 2],
}

const fn between(module: &'static str, of: [&'static str; 2]) -> Between {
    Between { module, of }
}

/// All modules of this kind.
pub const BETWEEN: &[Between] = &[
    between("std/async/patterns", [paths::ASYNC, paths::REGEX]),
    between("std/database/retry", [paths::ASYNC, paths::DATABASE]),
    between("std/encoding/retry", [paths::ASYNC, paths::ENCODING]),
    between("std/encoding/times", [paths::ENCODING, paths::TIME]),
    between("std/system/args/secrets", [paths::ARGS, paths::SECRET]),
    between("std/system/args/times", [paths::ARGS, paths::TIME]),
    between("std/system/args/uuids", [paths::ARGS, paths::UUID]),
    between("std/system/encoded", [paths::ENCODING, paths::UUID]),
    between("std/system/files/retry", [paths::ASYNC, paths::FILES]),
    between("std/system/html_uuid", [paths::HTML, paths::UUID]),
    between(
        "std/system/processes/retry",
        [paths::ASYNC, paths::PROCESSES],
    ),
    between("std/system/retry_env", [paths::ASYNC, paths::ENV]),
    between("std/system/retry_uuid", [paths::ASYNC, paths::UUID]),
    between("std/system/settings/retry", [paths::ASYNC, paths::SETTINGS]),
    between("std/system/tar/retry", [paths::ASYNC, paths::TAR]),
    between("std/system/zip/retry", [paths::ASYNC, paths::ZIP]),
];
