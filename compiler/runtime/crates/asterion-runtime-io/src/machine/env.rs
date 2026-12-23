//! Arguments and environment variables (PRG-12).

use std::ffi::OsStr;
use std::{env, fs};

use asterion_runtime_values::{text, values};

use super::zones;
use crate::files;

/// What says which zone the machine has, if the variable `TZ` does not.
const LOCAL_TIME: &str = "/etc/localtime";

/// The arguments of the program, as an `Array[String]`, without the name of the program.
#[must_use]
pub fn args() -> u64 {
    let arguments: Vec<u64> = env::args_os()
        .skip(1)
        .map(|argument| known(&argument))
        .collect();
    values::object_array(&arguments)
}

/// What the system has, as text. Bytes that are no UTF-8 are written as in a path of `Files`, so a
/// path stays the same one.
fn known(bytes: &OsStr) -> u64 {
    text::new(&files::text_of_bytes(bytes))
}

/// All environment variables, as an array of pairs, in the order of their names.
#[must_use]
pub fn vars() -> u64 {
    let mut variables: Vec<_> = env::vars_os().collect();
    variables.sort();
    let pairs: Vec<u64> = variables
        .iter()
        .map(|(name, value)| values::fields(0, &[known(name), known(value)], 0b11))
        .collect();
    values::object_array(&pairs)
}

/// The value of an environment variable as a `Result[String, EnvError]`, which is `Ok` with
/// its value or `Err(Missing(name))`.
#[must_use]
pub fn var(name: u64) -> u64 {
    let key = text::string(name);
    let value = env::var_os(&key);
    answer(&key, value.as_deref())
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

/// `Env.zone()` as a `Result[Zone, ZoneError]`: both hold only a name.
#[must_use]
pub fn zone() -> u64 {
    let local_time = fs::canonicalize(LOCAL_TIME).ok();
    let said = Said {
        variable: env::var_os("TZ").map(|name| name.to_string_lossy().into_owned()),
        local_time: local_time.map(|path| path.to_string_lossy().into_owned()),
        name: fs::read_to_string("/etc/timezone").ok(),
    };
    match zone_of(&said) {
        ZoneName::Known(name) => values::fields(0, &[text::new(&name)], 1),
        ZoneName::Unknown(name) => {
            let unknown = values::fields(0, &[text::new(&name)], 1);
            values::fields(1, &[unknown], 1)
        }
    }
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
    let in_folder = |path: &str| {
        let (_, name) = path.split_once("/zoneinfo/")?;
        let name = name.strip_prefix("posix/").unwrap_or(name);
        Some(name.to_owned()).filter(|name| zones::has(name))
    };
    let variable = said.variable.as_deref().unwrap_or_default();
    let variable = variable.strip_prefix(':').unwrap_or(variable);
    if !variable.is_empty() {
        return match in_folder(variable) {
            Some(name) => ZoneName::Known(name),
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

/// The seed of the inputs that tests make up, which `asterion test --seed` gives in a variable
/// (MOD-25).
#[must_use]
pub fn test_seed() -> u64 {
    let seed = env::var("ASTERION_TEST_SEED").ok();
    seed.and_then(|seed| seed.parse().ok()).unwrap_or(0)
}

/// The answer for a variable with this name, which has this value if it is in the environment.
fn answer(key: &str, value: Option<&OsStr>) -> u64 {
    if let Some(value) = value {
        values::fields(0, &[known(value)], 1)
    } else {
        let missing = values::fields(0, &[text::new(key)], 1);
        values::fields(1, &[missing], 1)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use asterion_abi::{SHAPE, Shape};
    use asterion_runtime_objects::{memory, objects};
    use asterion_runtime_values::text;

    use super::{Said, ZoneName, answer, zone_of};

    fn read_shape(object: u64) -> Shape {
        Shape::from_word(memory::read(object, SHAPE)).unwrap()
    }

    #[test]
    fn a_variable_that_is_set_is_an_ok_with_its_value() {
        let answer = answer("NAME", Some(OsStr::new("80")));
        assert_eq!(read_shape(answer).tag, 0);
        assert_eq!(text::string(objects::field(answer, 0)), "80");
        objects::release(answer);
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

    // [PRG-12]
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
        let copied = zone("", "/etc/localtime", "");
        assert_eq!(copied, unknown("/etc/localtime"));
    }

    #[test]
    fn a_missing_variable_is_an_err_of_missing_with_its_name() {
        let answer = answer("MISSING", None);
        assert_eq!(read_shape(answer).tag, 1);
        let missing = objects::field(answer, 0);
        assert_eq!(read_shape(missing).tag, 0);
        assert_eq!(text::string(objects::field(missing, 0)), "MISSING");
        objects::release(answer);
    }
}
