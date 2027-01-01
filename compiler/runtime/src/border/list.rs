//! The file with a line for each function.

use std::fmt::Write;

/// A function in the file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub(super) name: String,
    /// The instructions of a call. `None` if nobody counts them, for the reason in the heading.
    pub(super) count: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
enum Part {
    /// A heading, a comment, or an empty line.
    Text(String),
    Line(Line),
}

/// The whole file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct List(Vec<Part>);

impl List {
    /// Reads the file: a name and a number or `-` in each line, but for those that begin with `#`.
    pub(super) fn parse(text: &str) -> Self {
        let parts = text.lines().map(|line| {
            if line.is_empty() || line.starts_with('#') {
                return Part::Text(line.to_owned());
            }
            let (name, count) = line.split_once(' ').unwrap();
            let count = (count != "-").then(|| count.parse().unwrap());
            Part::Line(Line {
                name: name.to_owned(),
                count,
            })
        });
        Self(parts.collect())
    }

    pub(super) fn text(&self) -> String {
        let mut text = String::new();
        for part in &self.0 {
            match part {
                Part::Text(line) => writeln!(text, "{line}").unwrap(),
                Part::Line(Line { name, count }) => {
                    let count = count.map_or("-".to_owned(), |count| count.to_string());
                    writeln!(text, "{name} {count}").unwrap();
                }
            }
        }
        text
    }

    pub(super) fn lines(&self) -> impl Iterator<Item = &Line> {
        self.0.iter().filter_map(|part| match part {
            Part::Line(line) => Some(line),
            Part::Text(_) => None,
        })
    }

    pub(super) fn lines_mut(&mut self) -> impl Iterator<Item = &mut Line> {
        self.0.iter_mut().filter_map(|part| match part {
            Part::Line(line) => Some(line),
            Part::Text(_) => None,
        })
    }
}

// [GRD-15]
#[test]
fn a_list_is_written_as_it_was_read() {
    let text = "# Notes\n\n## compares\nast_text_equal 79\nast_files_open -\n";
    let list = List::parse(text);
    assert_eq!(list.text(), text);
    let counts: Vec<Option<u64>> = list.lines().map(|line| line.count).collect();
    assert_eq!(counts, [Some(79), None]);
}
