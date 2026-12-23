//! A mistake in an `asterion.toml` as a message of the compiler, with its line and a mark under the
//! code (ARC-22).

use std::ops::Range;
use std::path::Path;

use asterion_diag::{Location, Report};
use asterion_span::{Span, TextRange, TextSize};
use asterion_spec::SpecRule;
use toml::Spanned;
use toml::de::{DeTable, DeValue};

use crate::{disk, text};

/// Something that is wrong in an `asterion.toml`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Mistake {
    pub(crate) rule: SpecRule,
    pub(crate) at: At,
    pub(crate) message: String,
    /// What was meant, or what to do.
    pub(crate) note: Option<String>,
}

/// Where something is in the file.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum At {
    /// In these bytes.
    Range(Range<usize>),
    /// The last of these keys, each in the table of the one before it.
    Key(Vec<String>),
    /// The value of the last of these keys. The last one can also be a text in a list.
    Value(Vec<String>),
    /// The dependency with this name, for the program or for its tests.
    Dependency(String),
    /// The name of the package, or of a dependency.
    Named(String),
}

impl Mistake {
    /// The message for a person about the file at `path`.
    pub(crate) fn in_file(&self, path: &Path) -> String {
        let text = disk::read(path).unwrap_or_default();
        self.shown(path, &String::from_utf8_lossy(&text))
    }

    /// The same, if `text` is what the file at `path` has.
    pub(crate) fn shown(&self, path: &Path, text: &str) -> String {
        let file = DeTable::parse(text).ok();
        let table = file.as_ref().map(Spanned::get_ref);
        let range = match (&self.at, table) {
            (At::Range(range), _) => Some(range.clone()),
            (_, None) => None,
            (At::Key(keys), Some(table)) => find(table, keys).map(|found| found.key),
            (At::Value(keys), Some(table)) => find(table, keys).map(Found::best),
            (At::Dependency(name), Some(table)) => dependency(table, name),
            (At::Named(name), Some(table)) => {
                let keys = ["package", "name"].map(str::to_owned);
                let own = find(table, &keys).filter(|found| found.text == Some(name));
                own.map(Found::best).or_else(|| dependency(table, name))
            }
        };
        let range = within(text, range.unwrap_or_default());
        text::shown(path, text, |file| {
            let location = Location::Text(Span { file, range });
            let report = Report::new(self.rule, location, &*self.message);
            match &self.note {
                Some(note) => report.note(&**note),
                None => report,
            }
        })
    }
}

/// A key, or a text in a list, with its value.
struct Found<'file> {
    key: Range<usize>,
    /// The bytes of the value, if it is on one line.
    value: Option<Range<usize>>,
    /// The value, if it is a text.
    text: Option<&'file str>,
}

impl<'file> Found<'file> {
    fn new(key: Range<usize>, value: &'file Spanned<DeValue<'_>>) -> Self {
        let is_short = !matches!(value.get_ref(), DeValue::Table(_) | DeValue::Array(_));
        Self {
            key,
            value: is_short.then(|| value.span()),
            text: value.get_ref().as_str(),
        }
    }

    /// What to mark for a wrong value.
    fn best(self) -> Range<usize> {
        self.value.unwrap_or(self.key)
    }
}

/// What the last of `keys` names. If it is not there, what the one before it names.
fn find<'file>(table: &'file DeTable<'_>, keys: &[String]) -> Option<Found<'file>> {
    let (first, rest) = keys.split_first()?;
    let (key, value) = table.iter().find(|(key, _)| key.get_ref() == first)?;
    let inside = match value.get_ref() {
        DeValue::Table(inside) => find(inside, rest),
        DeValue::Array(values) => rest.first().and_then(|wanted| {
            let mut values = values.iter();
            let value = values.find(|value| value.get_ref().as_str() == Some(wanted))?;
            Some(Found::new(value.span(), value))
        }),
        DeValue::String(_)
        | DeValue::Integer(_)
        | DeValue::Float(_)
        | DeValue::Boolean(_)
        | DeValue::Datetime(_) => None,
    };
    Some(inside.unwrap_or_else(|| Found::new(key.span(), value)))
}

/// Where the dependency `name` is.
fn dependency(table: &DeTable<'_>, name: &str) -> Option<Range<usize>> {
    let places = ["dependencies", "dev_dependencies"].into_iter();
    let mut keys = places.filter_map(|key| {
        let listed = table.iter().find(|(found, _)| found.get_ref() == key)?.1;
        let listed = listed.get_ref().as_table()?;
        let (key, _) = listed.iter().find(|(found, _)| found.get_ref() == name)?;
        Some(key.span())
    });
    keys.next()
}

/// `range` as a range of `text`, also if it goes on after its end.
fn within(text: &str, range: Range<usize>) -> TextRange {
    let size = |at: usize| TextSize::try_from(at.min(text.len())).unwrap_or_default();
    let (start, end) = (size(range.start), size(range.end));
    TextRange::new(start, end.max(start))
}
