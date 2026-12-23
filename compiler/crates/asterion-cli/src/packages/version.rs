//! The version of a package: three numbers, such as `1.4.0`, and sometimes a tag after them.

use std::cmp::Ordering;
use std::fmt::{self, Display, Formatter};

use asterion_compile::Number;

/// The version of a package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Version {
    numbers: Numbers,
    /// The parts of the tag of a version that is not finished, such as `beta` and `1`.
    tag: Vec<String>,
}

/// The versions that a package asks for, such as `2.1`: this version, and the later ones that are
/// compatible with it (PKG-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Requirement {
    /// As it is written in `asterion.toml`.
    text: String,
    least: Version,
}

/// The three numbers of a version.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Numbers {
    first: u64,
    second: u64,
    third: u64,
}

/// The version of this `asterion`.
pub(crate) fn of_asterion() -> Version {
    // Cargo accepts no version that this does not read, and a test looks at the one that we have.
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}

/// Whether this `asterion` is one of the versions. One with a tag is as good as its three numbers,
/// so that people can try their packages with it (PKG-33).
pub(crate) fn is_this(asterion: &Requirement) -> bool {
    let this = of_asterion();
    asterion.allows(&this) || asterion.allows(&this.finished())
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
    /// `number` (PKG-14). `None` if any change is allowed: when this version has a tag and `next`
    /// is a later version with the same numbers, because it is not finished and promises nothing.
    pub(crate) fn least_after(&self, number: Number, next: &Self) -> Option<Numbers> {
        if !self.tag.is_empty() && self.numbers == next.numbers && self < next {
            return None;
        }
        Some(self.numbers.least_after(number))
    }

    /// The lowest version that can be published after this one, with a change that needs `number`.
    pub(crate) fn next_after(&self, number: Number) -> Numbers {
        let least = self.numbers.least_after(number);
        if least > self.numbers {
            return least;
        }
        Numbers {
            third: least.third.saturating_add(1),
            ..least
        }
    }

    /// The version without its tag.
    pub(crate) fn finished(&self) -> Self {
        Self {
            numbers: self.numbers,
            tag: Vec::new(),
        }
    }

    /// What a version after this one has to be, when its changes need `least`, as words after
    /// "it has to be". A version with a tag promises nothing, so a later one with the same
    /// numbers is always enough (PKG-14).
    pub(crate) fn needs_after(&self, least: Numbers) -> String {
        match (self.tag.is_empty(), least > self.numbers) {
            (false, true) => format!(
                "a later version with the numbers {}, or at least {least}",
                self.numbers
            ),
            (true, true) => format!("at least {least}"),
            (true | false, false) => format!("higher than {self}"),
        }
    }

    /// Whether the numbers of this version are `least` or higher. A tag does not count: compared
    /// with other versions, a version counts as its three numbers (PKG-14).
    pub(crate) fn at_least(&self, least: Numbers) -> bool {
        self.numbers() >= least
    }

    /// The versions that this one is compatible with, such as `1.x`, or `0.4.x` before `1.0.0`.
    /// A version with a tag is not compatible with another one (PKG-14), so it keeps its tag.
    pub(crate) fn line(&self) -> String {
        if !self.tag.is_empty() {
            return self.to_string();
        }
        match self.numbers {
            Numbers {
                first: 0, second, ..
            } => format!("0.{second}.x"),
            Numbers { first, .. } => format!("{first}.x"),
        }
    }

    /// The shortest text that asks for the versions that this one is compatible with, such as `2`.
    pub(crate) fn shortest(&self) -> String {
        let line = self.line();
        line.strip_suffix(".x").map_or(line.clone(), str::to_owned)
    }

    /// Whether code that works with the lower one of the two works with the other one (PKG-14).
    pub(crate) fn is_compatible(&self, other: &Self) -> bool {
        self.line() == other.line()
    }

    /// Whether the version has no tag. One with a tag promises nothing (PKG-14).
    pub(crate) fn is_finished(&self) -> bool {
        self.tag.is_empty()
    }

    pub(crate) fn numbers(&self) -> Numbers {
        self.numbers
    }
}

impl Requirement {
    /// Reads one, two, or three numbers, or a whole version with a tag. `0` alone is not enough,
    /// because `0.4.0` and `0.5.0` are not compatible (PKG-14).
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let least = match text.split('.').count() {
            _ if text.contains('-') => Version::parse(text),
            1 if text != "0" => Version::parse(&format!("{text}.0.0")),
            2 => Version::parse(&format!("{text}.0")),
            _ => Version::parse(text),
        };
        Some(Self {
            text: text.to_owned(),
            least: least?,
        })
    }

    /// Whether `version` is one of the versions.
    pub(crate) fn allows(&self, version: &Version) -> bool {
        version.is_compatible(&self.least) && *version >= self.least
    }

    /// Whether one version can be enough for both.
    pub(crate) fn agrees_with(&self, other: &Self) -> bool {
        self.least.is_compatible(&other.least)
    }
}

impl Display for Requirement {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.text)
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

    use super::{Requirement, Version, is_this, of_asterion};

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    // [PKG-33]
    #[test]
    fn this_asterion_fits_what_it_writes_for_a_new_package() {
        let this = of_asterion();
        assert_eq!(this.to_string(), env!("CARGO_PKG_VERSION"));
        let written = Requirement::parse(&this.finished().shortest()).unwrap();
        assert!(is_this(&written));
        assert!(!is_this(&Requirement::parse("999").unwrap()));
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

    // [PKG-13]
    #[test]
    fn a_dependency_asks_for_a_version_and_the_compatible_ones_after_it() {
        let allows = |asked: &str, text: &str| {
            let asked = Requirement::parse(asked).unwrap();
            asked.allows(&version(text))
        };
        for (asked, fits, does_not) in [
            ("2", "2.9.0", "3.0.0"),
            ("2.1", "2.1.0", "2.0.9"),
            ("2.1.3", "2.2.0", "2.1.2"),
            ("0.4", "0.4.7", "0.5.0"),
            ("2.1", "2.1.0", "2.2.0-beta.1"),
            ("2.0.0-beta.1", "2.0.0-beta.1", "2.0.0"),
        ] {
            assert!(allows(asked, fits), "{asked} {fits}");
            assert!(!allows(asked, does_not), "{asked} {does_not}");
        }
        for wrong in ["0", "", "2.x", "^2.1", "2.1.3.4", "2-beta", "02.1", "2."] {
            assert_eq!(Requirement::parse(wrong), None, "{wrong}");
        }
    }

    // [PKG-14]
    #[test]
    fn a_version_with_a_tag_keeps_its_tag_in_its_line() {
        assert_eq!(version("2.0.0-beta.1").line(), "2.0.0-beta.1");
        assert_eq!(version("1.4.0-alpha.2").line(), "1.4.0-alpha.2");
        assert_eq!(version("2.0.0").line(), "2.x");
        assert_eq!(version("0.4.2").line(), "0.4.x");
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

    // [PKG-14]
    #[test]
    fn a_version_with_a_tag_counts_as_its_numbers() {
        let least = version("1.0.0").numbers().least_after(Number::First);
        assert!(version("2.0.0-beta.1").at_least(least));
        assert!(version("2.0.0").at_least(least));
        assert!(!version("1.9.0").at_least(least));
    }

    // [PKG-14]
    #[test]
    fn a_change_needs_a_version_after_the_earlier_one() {
        let least = |from, to| {
            version(from)
                .least_after(Number::First, &version(to))
                .map(|numbers| numbers.to_string())
        };
        assert_eq!(
            least("2.0.0-beta.2", "2.0.0-beta.1"),
            Some("3.0.0".to_owned())
        );
        assert_eq!(
            least("2.0.0-beta.1", "2.0.0-beta.1"),
            Some("3.0.0".to_owned())
        );
        assert_eq!(least("2.0.0-beta.1", "2.0.0-beta.2"), None);
    }
}
