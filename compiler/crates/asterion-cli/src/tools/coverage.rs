//! `asterion test --coverage`: which lines of a program its tests reach (CMD-03).
//!
//! The compiled code notes each point that it comes to (`Program::points`) in memory that it shares
//! with this process, and what was noted is shown as a table and written in the format of lcov.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{self, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};

use asterion_compile::Compilation;
use asterion_core::Point;

use crate::build::native;
use crate::disk::{self, Use};
use crate::test::Variable;

/// The file in the format of lcov, inside of `dist`. This is the name that other programs look for.
const FILE: &str = "lcov.info";

/// The points of a program, and the memory where its tests note them.
pub(crate) struct Coverage {
    /// For each file, its lines with code, and for each line the numbers of its points.
    files: BTreeMap<String, BTreeMap<u32, Vec<usize>>>,
    /// The system keeps the memory until this is closed.
    _open: OwnedFd,
    memory: PathBuf,
}

impl Coverage {
    /// Makes the memory for the points of a program. `None` on a system that has no such memory,
    /// where no native program runs either.
    pub(crate) fn new(points: &[Point], compilation: &Compilation) -> Option<Self> {
        let mut files: BTreeMap<_, BTreeMap<_, Vec<_>>> = BTreeMap::new();
        for (number, point) in points.iter().enumerate() {
            let path = compilation.files[point.file].path();
            let path = path.strip_prefix("./").unwrap_or(path).to_owned();
            let lines = files.entry(path).or_default();
            lines.entry(point.line).or_default().push(number);
        }
        let (open, memory) = native::shared_in_memory("asterion-coverage", &vec![0; points.len()])?;
        Some(Self {
            files,
            _open: open,
            memory,
        })
    }

    /// The variable of the environment that tells the runtime library where the memory is.
    pub(crate) fn variable(&self) -> Variable {
        Variable {
            name: "ASTERION_COVERAGE",
            value: self.memory.to_string_lossy().into_owned(),
        }
    }

    /// Shows what the tests reached, and writes it into the folder `dist` of the package in
    /// `folder`.
    pub(crate) fn show(
        &self,
        folder: &Path,
        out: &mut impl Write,
        err: &mut impl Write,
    ) -> io::Result<()> {
        let noted = disk::read(&self.memory)?;
        let is_reached = |points: &Vec<usize>| {
            let mut points = points.iter();
            points.any(|point| noted.get(*point).is_some_and(|byte| *byte != 0))
        };
        let files = self.files.iter().map(|(path, lines)| {
            let lines = lines.iter();
            let lines = lines.map(|(line, points)| (*line, is_reached(points)));
            Covered {
                path,
                lines: lines.collect(),
            }
        });
        let files: Vec<_> = files.collect();
        write!(out, "\n{}", table(&files))?;
        let dist = folder.join("dist");
        disk::create_folder(&dist)?;
        disk::write_inside(&dist, FILE, lcov(&files).as_bytes(), Use::Reading)?;
        writeln!(err, "wrote {}", dist.join(FILE).display())
    }
}

/// A file with its lines that have code, and whether each was reached.
struct Covered<'files> {
    path: &'files str,
    lines: BTreeMap<u32, bool>,
}

impl Covered<'_> {
    fn reached(&self) -> usize {
        self.lines
            .values()
            .filter(|is_reached| **is_reached)
            .count()
    }

    /// The lines that no test reached, such as `4, 9-12`. Lines without code do not end a group.
    fn missed(&self) -> String {
        let mut groups: Vec<(u32, u32)> = Vec::new();
        let mut is_open = false;
        for (line, is_reached) in &self.lines {
            if *is_reached {
                is_open = false;
                continue;
            }
            match groups.last_mut().filter(|_| is_open) {
                Some((_, last)) => *last = *line,
                None => groups.push((*line, *line)),
            }
            is_open = true;
        }
        let groups = groups.iter().map(|(first, last)| {
            if first == last {
                first.to_string()
            } else {
                format!("{first}-{last}")
            }
        });
        groups.collect::<Vec<_>>().join(", ")
    }
}

/// A line for each file with how much of it was reached and the lines that were missed, and one for
/// all files.
fn table(files: &[Covered<'_>]) -> String {
    let all = "all files";
    let width = files.iter().map(|file| file.path.len()).max();
    let width = width.unwrap_or_default().max(all.len());
    let mut out = String::new();
    let mut add = |name: &str, reached: usize, count: usize, missed: &str| {
        // Only everything is 100%.
        let percent = (reached * 100).checked_div(count).unwrap_or(100);
        let missed = match missed {
            "" => String::new(),
            missed => format!("  missed: {missed}"),
        };
        let numbers = format!("{reached} of {count}");
        let row = format!("{name:width$}  {percent:>3}%  {numbers}{missed}");
        writeln!(out, "{row}").ok();
    };
    for file in files {
        add(file.path, file.reached(), file.lines.len(), &file.missed());
    }
    let reached = files.iter().map(Covered::reached).sum();
    let count = files.iter().map(|file| file.lines.len()).sum();
    add(all, reached, count, "");
    out
}

/// The same for other programs, such as editors and services that compare it over time.
fn lcov(files: &[Covered<'_>]) -> String {
    let mut out = String::new();
    for file in files {
        writeln!(out, "SF:{}", file.path).ok();
        for (line, is_reached) in &file.lines {
            writeln!(out, "DA:{line},{}", u8::from(*is_reached)).ok();
        }
        writeln!(out, "LF:{}", file.lines.len()).ok();
        writeln!(out, "LH:{}\nend_of_record", file.reached()).ok();
    }
    out
}

#[cfg(test)]
mod tests {
    use std::slice;

    use super::{Covered, lcov, table};

    // [CMD-03]
    #[test]
    fn missed_lines_are_in_groups_and_only_everything_is_all() {
        let lines = |missed: &[u32], count: u32| {
            let lines = (1..=count).map(|line| (line * 2, !missed.contains(&line)));
            lines.collect()
        };
        let files = [
            Covered {
                path: "src/cart.ast",
                lines: lines(&[2, 3, 7], 200),
            },
            Covered {
                path: "src/tea.ast",
                lines: lines(&[], 3),
            },
        ];
        let expected = "src/cart.ast   98%  197 of 200  missed: 4-6, 14\n\
                        src/tea.ast   100%  3 of 3\n\
                        all files      98%  200 of 203\n";
        assert_eq!(table(&files), expected);
        let [_, tea] = &files;
        let expected = "SF:src/tea.ast\nDA:2,1\nDA:4,1\nDA:6,1\nLF:3\nLH:3\nend_of_record\n";
        assert_eq!(lcov(slice::from_ref(tea)), expected);
    }
}
