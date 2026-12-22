//! What the tests of the system share: how long they wait, and the targets.

use std::time::Duration;

/// How long a test waits for something that a correct program does quickly. A busy machine can
/// be slow, so this is generous. Only a broken program runs into it.
pub(super) const DEADLINE: Duration = Duration::from_secs(15);

/// The targets that do the same.
pub(super) const TARGETS: [&str; 2] = ["native", "browser"];
