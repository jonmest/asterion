//! Arguments and environment variables (PRG-12).

use std::env;
use std::ffi::OsStr;

use asterion_runtime_values::{text, values};

/// The arguments of the program, as an `Array[String]`, without the name of the program.
#[must_use]
pub fn args() -> u64 {
    let arguments: Vec<u64> = env::args_os()
        .skip(1)
        .map(|argument| text::new(&argument.to_string_lossy()))
        .collect();
    values::object_array(&arguments)
}

/// The value of an environment variable as a `Result[String, EnvError]`, which is `Ok` with
/// its value or `Err(Missing(name))`.
#[must_use]
pub fn var(name: u64) -> u64 {
    let key = text::string(name);
    let value = env::var_os(&key);
    answer(&key, value.as_deref())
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
        let text = text::new(&value.to_string_lossy());
        values::fields(0, &[text], 1)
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

    use super::answer;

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
