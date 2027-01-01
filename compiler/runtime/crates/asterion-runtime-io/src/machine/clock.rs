//! The clock of the system, in microseconds since the start of 1970 in UTC (PRG-14), one that never
//! goes back, and the time zone that the system is set to (PRG-135).

use std::sync::{LazyLock, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs};

use asterion_runtime_values::{text, values};

use super::zones;

/// What says which zone the machine has, if the variable `TZ` does not.
const LOCAL_TIME: &str = "/etc/localtime";

/// When the program started.
static STARTED: LazyLock<Duration> = LazyLock::new(since_boot);

/// Starts the clock of [`elapsed`].
pub fn start() {
    LazyLock::force(&STARTED);
}

/// The moment of the call, as the word that a `Time` is.
#[must_use]
pub fn now() -> u64 {
    micros(SystemTime::now()).cast_unsigned()
}

/// The time since [`start`], as the word that a `Duration` is.
#[must_use]
pub fn elapsed() -> u64 {
    // Without `start`, this call starts the clock, so that is done before it is looked at.
    let started = *STARTED;
    let elapsed = since_boot().saturating_sub(started);
    let elapsed = i64::try_from(elapsed.as_micros());
    elapsed.unwrap_or(i64::MAX).cast_unsigned()
}

/// The time since the machine started, also what it slept. `Instant` leaves that out, and then a program
/// on a laptop that was closed, or in a virtual machine that was stopped, believes that it still has a
/// lock that ended long ago.
fn since_boot() -> Duration {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is valid for writing.
    unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &raw mut now) };
    let seconds = u64::try_from(now.tv_sec).unwrap_or(0);
    let nanos = u32::try_from(now.tv_nsec).unwrap_or(0);
    Duration::new(seconds, nanos)
}

/// A moment by the clock that goes on while the machine sleeps, for how long something lay unused that the
/// other side can have given up meanwhile, such as a connection. `Instant` stands still then.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(Duration);

impl Moment {
    /// The moment of the call.
    #[must_use]
    pub fn now() -> Moment {
        Moment(since_boot())
    }

    /// The time since this moment.
    #[must_use]
    pub fn elapsed(self) -> Duration {
        since_boot().saturating_sub(self.0)
    }

    /// The moment as nanoseconds since the machine started, for an atomic word.
    #[must_use]
    pub fn nanos(self) -> u64 {
        u64::try_from(self.0.as_nanos()).unwrap_or(u64::MAX)
    }

    /// The moment that is this many nanoseconds since the machine started.
    #[must_use]
    pub fn from_nanos(nanos: u64) -> Moment {
        Moment(Duration::from_nanos(nanos))
    }
}

/// The microseconds from the start of 1970 to a moment, rounded down, which are negative before it.
pub(crate) fn micros(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(elapsed) => i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX),
        Err(error) => {
            let before = error.duration().as_nanos().div_ceil(1000);
            i64::try_from(before).unwrap_or(i64::MAX).saturating_neg()
        }
    }
}

/// What a machine says about its time zone.
#[derive(Debug, Default)]
struct Said {
    /// The variable `TZ`.
    variable: Option<String>,
    /// The path that `/etc/localtime` leads to, if it is there. It is its own path if it is no link.
    local_time: Option<String>,
    /// The content of `/etc/timezone`.
    name: Option<String>,
}

/// What the zone of a machine is called.
#[derive(Debug, PartialEq, Eq)]
enum ZoneName {
    /// A name that the database of time zones has.
    Known(String),
    /// Something else, or the path of a file that does not say which zone it has.
    Unknown(String),
}

/// `Clock.zone()` as a `Result[Zone, TimeError]`. A `Zone` is its name.
#[must_use]
pub fn zone() -> u64 {
    match zone_name() {
        ZoneName::Known(name) => values::fields(0, &[text::new(name)], 0b1),
        ZoneName::Unknown(name) => values::fields(1, &[not_read(name)], 0b1),
    }
}

/// Whether the file with the names of zones is needed, which is only when `/etc/localtime`
/// neither leads into the database of zones nor is missing.
fn needs_name(local_time: Option<&str>) -> bool {
    local_time.is_some_and(|path| in_folder(path).is_none())
}

/// The name of a zone that a path into the database of zones has.
fn in_folder(path: &str) -> Option<String> {
    let (_, name) = path.split_once("/zoneinfo/")?;
    let name = name.strip_prefix("posix/").unwrap_or(name);
    Some(name.to_owned()).filter(|name| zones::has(name))
}

/// The zone that the machine has, read once because nothing in a program changes it.
fn zone_name() -> &'static ZoneName {
    static ZONE: OnceLock<ZoneName> = OnceLock::new();
    ZONE.get_or_init(|| {
        let variable = env::var_os("TZ").map(|name| name.to_string_lossy().into_owned());
        let said = if variable.is_some() {
            Said {
                variable,
                local_time: None,
                name: None,
            }
        } else {
            let local_time = fs::canonicalize(LOCAL_TIME)
                .ok()
                .map(|path| path.to_string_lossy().into_owned());
            let name = needs_name(local_time.as_deref())
                .then(|| fs::read_to_string("/etc/timezone").ok())
                .flatten();
            Said {
                variable: None,
                local_time,
                name,
            }
        };
        zone_of(&said)
    })
}

/// A `TimeError` with the text, what was asked for as `Zone.parse` says it, and the problem `NotRead`.
fn not_read(name: &str) -> u64 {
    let form = text::new("a time zone such as `Europe/Stockholm`");
    let problem = values::fields(0, &[], 0);
    values::fields(0, &[text::new(name), form, problem], 0b111)
}

/// The zone that the first of these names.
fn zone_of(said: &Said) -> ZoneName {
    let known = |name: &str| {
        if zones::has(name) {
            ZoneName::Known(name.to_owned())
        } else {
            ZoneName::Unknown(name.to_owned())
        }
    };
    if let Some(variable) = &said.variable {
        let variable = variable.strip_prefix(':').unwrap_or(variable);
        return match in_folder(variable) {
            Some(name) => ZoneName::Known(name),
            // As for every other program of the system.
            None if variable.is_empty() => ZoneName::Known("UTC".to_owned()),
            None => known(variable),
        };
    }
    let Some(path) = &said.local_time else {
        return ZoneName::Known("UTC".to_owned());
    };
    let name = said.name.as_deref().map(str::trim);
    match (in_folder(path), name) {
        (Some(name), _) => ZoneName::Known(name),
        (None, Some(name)) if !name.is_empty() => known(name),
        (None, Some(_) | None) => ZoneName::Unknown(LOCAL_TIME.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::{Said, ZoneName, elapsed, in_folder, micros, needs_name, zone_name, zone_of};

    // [PRG-14]
    #[test]
    fn moments_become_microseconds_on_both_sides_of_the_start() {
        let after = UNIX_EPOCH + Duration::from_nanos(1_234_999);
        assert_eq!(micros(after), 1234);
        let before = UNIX_EPOCH - Duration::from_nanos(5001);
        assert_eq!(micros(before), -6);
    }

    // [PRG-135]
    #[test]
    fn the_time_that_passed_never_goes_back() {
        let mut last = elapsed();
        for _ in 0..10_000 {
            let now = elapsed();
            assert!(now >= last);
            last = now;
        }
    }

    /// The zone of a machine with this variable, this path, and this file with a name.
    fn zone(variable: &str, local_time: &str, name: &str) -> ZoneName {
        let some = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty());
        zone_of(&Said {
            variable: some(variable),
            local_time: some(local_time),
            name: some(name),
        })
    }

    // [PRG-135]
    #[test]
    fn the_zone_of_the_machine_is_the_first_that_something_names() {
        let link = "/usr/share/zoneinfo/Europe/Stockholm";
        let known = |name: &str| ZoneName::Known(name.to_owned());
        let unknown = |name: &str| ZoneName::Unknown(name.to_owned());
        let stockholm = known("Europe/Stockholm");
        assert_eq!(zone("", "", ""), known("UTC"));
        assert_eq!(zone("", link, "Asia/Tokyo\n"), stockholm);
        assert_eq!(zone("", "/etc/localtime", "Europe/Stockholm\n"), stockholm);
        assert_eq!(zone(":Europe/Stockholm", "", ""), stockholm);
        assert_eq!(zone(link, "", ""), stockholm);
        assert_eq!(zone("Asia/Tokyo", link, ""), known("Asia/Tokyo"));
        assert_eq!(zone("CET-1CEST", link, ""), unknown("CET-1CEST"));
        let empty = Said {
            variable: Some(String::new()),
            local_time: Some(link.to_owned()),
            name: None,
        };
        assert_eq!(zone_of(&empty), known("UTC"));
        let copied = zone("", "/etc/localtime", "");
        assert_eq!(copied, unknown("/etc/localtime"));
    }

    // [PRG-135]
    #[test]
    fn the_time_zone_file_is_only_read_when_the_link_does_not_name_a_zone() {
        assert!(in_folder("/usr/share/zoneinfo/posix/Asia/Tokyo").is_some());
        assert!(in_folder("/etc/localtime").is_none());
        assert!(!needs_name(Some("/usr/share/zoneinfo/Europe/Stockholm")));
        assert!(needs_name(Some("/etc/localtime")));
        assert!(!needs_name(None));
    }

    // [PRG-135]
    #[test]
    fn the_zone_of_the_machine_is_read_once() {
        assert!(std::ptr::eq(zone_name(), zone_name()));
    }
    }
