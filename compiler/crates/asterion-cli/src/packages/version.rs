//! The version of a package: three numbers, such as `1.4.0`, and sometimes a tag after them.

use std::cmp::Ordering;
use std::fmt::{self, Display, Formatter};

use asterion_compile::Number;

/// The version of a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Version {
    numbers: Numbers,
    /// The parts of the tag of a version that is not finished, such as `beta` and `1`.
    tag: Vec<String>,
}

/// The three numbers of a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Numbers {
    first: u64,
    second: u64,
    third: u64,
}

impl Version {
    /// Reads three numbers with `.` between them, and optionally `-` and a tag. A number has only
    /// digits, and no `0` in front. A tag has parts with `.` between them, of letters, digits,
    /// and `-`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (numbers, tag) = match text.split_once('-') {
            Some((numbers, tag)) => (numbers, Some(tag)),
            None => (text, None),
        };
        let mut parts = numbers.split('.').map(number);
        let numbers = Numbers {
            first: parts.next()??,
            second: parts.next()??,
            third: parts.next()??,
        };
        if parts.next().is_some() {
            return None;
        }
        let is_part = |part: &&str| {
            let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-';
            let is_number = part.bytes().all(|byte| byte.is_ascii_digit());
            !part.is_empty()
                && part.bytes().all(is_allowed)
                && (!is_number || number(part).is_some())
        };
        let tag: Vec<_> = tag.into_iter().flat_map(|tag| tag.split('.')).collect();
        let tag = tag.iter().all(is_part).then_some(tag)?;
        Some(Self {
            numbers,
            tag: tag.into_iter().map(str::to_owned).collect(),
        })
    }

    /// The lowest numbers that the version after this one can have, after a change that needs
    /// `number` (PKG-14). `None` if any change is allowed, which is so between two versions with
    /// the same numbers of which this one has a tag: it is not finished and promises nothing.
    pub(crate) fn least_after(&self, number: Number, next: &Self) -> Option<Numbers> {
        if !self.tag.is_empty() && self.numbers == next.numbers {
            return None;
        }
        Some(self.numbers.least_after(number))
    }

    /// The versions that this one is compatible with, such as `1.x`, or `0.4.x` before `1.0.0`.
    pub(crate) fn line(&self) -> String {
        match self.numbers {
            Numbers {
                first: 0, second, ..
            } => format!("0.{second}.x"),
            Numbers { first, .. } => format!("{first}.x"),
        }
    }

    pub(crate) fn numbers(&self) -> Numbers {
        self.numbers
    }
}

/// A number without a `0` in front.
fn number(text: &str) -> Option<u64> {
    let is_plain = text == "0" || !text.starts_with('0');
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    (is_plain && digits).then(|| text.parse().ok())?
}

impl Numbers {
    /// Before `1.0.0`, each number does the work of the one in front of it.
    fn least_after(self, number: Number) -> Self {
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

impl Ord for Version {
    /// A version with a tag comes before the one without it. Two tags are compared part by part:
    /// numbers by their value, and before text.
    fn cmp(&self, other: &Self) -> Ordering {
        let by_numbers = self.numbers.cmp(&other.numbers);
        let by_tag = match (self.tag.is_empty(), other.tag.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let key = |part: &String| (number(part).is_none(), number(part), part.clone());
                let one = self.tag.iter().map(key);
                one.cmp(other.tag.iter().map(key))
            }
        };
        by_numbers.then(by_tag)
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Display for Numbers {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.first, self.second, self.third)
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.numbers)?;
        if !self.tag.is_empty() {
            write!(f, "-{}", self.tag.join("."))?;
        }
        Ok(())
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
    fn a_version_is_three_numbers_and_sometimes_a_tag() {
        assert_eq!(version("1.4.0").to_string(), "1.4.0");
        assert_eq!(version("2.0.0-beta.1").to_string(), "2.0.0-beta.1");
        let wrong = [
            "1.4",
            "1.4.0.1",
            "1.4.x",
            "01.4.0",
            "1..0",
            "",
            "+1.4.0",
            "1.4.0-",
            "1.4.0-a..b",
            "1.4.0-01",
            "1.4.0-a_b",
            "1.4.0+build",
        ];
        for wrong in wrong {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }

    // [PKG-01]
    #[test]
    fn versions_have_an_order() {
        let order = [
            "1.9.7",
            "1.10.0-alpha",
            "1.10.0-alpha.1",
            "1.10.0-alpha.beta",
            "1.10.0-beta.2",
            "1.10.0-beta.11",
            "1.10.0-rc.1",
            "1.10.0",
            "2.0.0",
        ];
        for pair in order.windows(2) {
            let [lower, higher] = pair else { continue };
            assert!(version(lower) < version(higher), "{lower} < {higher}");
        }
    }

    // [PKG-14]
    #[test]
    fn the_lowest_version_after_a_change() {
        let after = |text, number| {
            let least = version(text).least_after(number, &version("9.9.9"));
            least.unwrap().to_string()
        };
        assert_eq!(after("1.4.2", Number::First), "2.0.0");
        assert_eq!(after("1.4.2", Number::Second), "1.5.0");
        assert_eq!(after("1.4.2", Number::Third), "1.4.2");
        assert_eq!(after("0.4.2", Number::First), "0.5.0");
        assert_eq!(after("0.4.2", Number::Second), "0.4.3");
        assert_eq!(after("1.4.2-beta", Number::First), "2.0.0");
    }

    // [PKG-14]
    #[test]
    fn a_version_with_a_tag_promises_nothing_until_it_is_finished() {
        let free = |from, to| {
            version(from)
                .least_after(Number::First, &version(to))
                .is_none()
        };
        assert!(free("2.0.0-beta.1", "2.0.0-beta.2"));
        assert!(free("2.0.0-beta.2", "2.0.0"));
        assert!(!free("2.0.0", "2.0.0-beta.2"));
        assert!(!free("2.0.0-beta.1", "2.0.1"));
    }
}
