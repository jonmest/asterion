//! The version of a package: three numbers, such as `1.4.0`.

use std::fmt::{self, Display, Formatter};

use asterion_compile::Number;

/// The version of a package.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Version {
    first: u64,
    second: u64,
    third: u64,
}

impl Version {
    /// Reads three numbers with `.` between them. A number has only digits, and no `0` in front.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let mut numbers = text.split('.').map(|number| {
            let is_plain = number == "0" || !number.starts_with('0');
            let digits = number.bytes().all(|byte| byte.is_ascii_digit());
            (is_plain && digits).then(|| number.parse().ok())?
        });
        let version = Self {
            first: numbers.next()??,
            second: numbers.next()??,
            third: numbers.next()??,
        };
        numbers.next().is_none().then_some(version)
    }

    /// The lowest version that can follow this one after a change that needs `number` (PKG-14).
    /// Before `1.0.0`, each number does the work of the one in front of it.
    pub(crate) fn least_after(self, number: Number) -> Self {
        let Self {
            first,
            second,
            third,
        } = self;
        let next = |number: u64| number.saturating_add(1);
        match (number, first) {
            (Number::Third, _) => self,
            (Number::Second, 0) => Self {
                third: next(third),
                ..self
            },
            (Number::First, 0) | (Number::Second, _) => Self {
                first,
                second: next(second),
                third: 0,
            },
            (Number::First, _) => Self {
                first: next(first),
                second: 0,
                third: 0,
            },
        }
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.first, self.second, self.third)
    }
}

#[cfg(test)]
mod tests {
    use asterion_compile::Number;

    use super::Version;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    // [PKG-01]
    #[test]
    fn a_version_is_three_numbers() {
        assert_eq!(version("1.4.0").to_string(), "1.4.0");
        assert!(version("1.10.0") > version("1.9.7"));
        for wrong in [
            "1.4",
            "1.4.0.1",
            "1.4.x",
            "01.4.0",
            "1..0",
            "",
            "1.4.0-beta",
            "+1.4.0",
        ] {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }

    // [PKG-14]
    #[test]
    fn the_lowest_version_after_a_change() {
        let after = |text, number| version(text).least_after(number).to_string();
        assert_eq!(after("1.4.2", Number::First), "2.0.0");
        assert_eq!(after("1.4.2", Number::Second), "1.5.0");
        assert_eq!(after("1.4.2", Number::Third), "1.4.2");
        assert_eq!(after("0.4.2", Number::First), "0.5.0");
        assert_eq!(after("0.4.2", Number::Second), "0.4.3");
    }
}
