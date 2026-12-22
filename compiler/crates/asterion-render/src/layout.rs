//! Puts the two sides of a difference on lines that are not too long, at the same places in both.

use asterion_diag::{Item, List, Part, Side};

/// How a piece of a line is marked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// The same on both sides.
    Same,
    /// Different on both sides, and that is the problem: `^`.
    Changed,
    /// Different, but that is no problem. Not marked.
    Fits,
    /// Only on one side: `-` for what is needed, `+` for what there is.
    Only(Side),
}

/// A piece of a line, on both sides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) expected: String,
    pub(crate) actual: String,
    pub(crate) mark: Mark,
}

/// A line of both sides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Line {
    /// How many spaces the line starts with.
    pub(crate) indent: usize,
    pub(crate) pieces: Vec<Piece>,
}

impl Line {
    /// Whether both sides of the line are the same.
    pub(crate) fn is_same(&self) -> bool {
        self.pieces.iter().all(|piece| piece.mark == Mark::Same)
    }

    /// Whether one side has nothing on this line.
    pub(crate) fn only(&self) -> Option<Side> {
        let is_empty = |side| {
            let mut texts = self.pieces.iter().map(|piece| piece.text(side));
            texts.all(str::is_empty)
        };
        match (is_empty(Side::Expected), is_empty(Side::Actual)) {
            (true, false) => Some(Side::Actual),
            (false, true) => Some(Side::Expected),
            (true, true) | (false, false) => None,
        }
    }
}

impl Piece {
    fn same(text: &str) -> Self {
        Self {
            expected: text.to_owned(),
            actual: text.to_owned(),
            mark: Mark::Same,
        }
    }

    fn only(side: Side, text: String) -> Self {
        let (expected, actual) = match side {
            Side::Expected => (text, String::new()),
            Side::Actual => (String::new(), text),
        };
        Self {
            expected,
            actual,
            mark: Mark::Only(side),
        }
    }

    fn fits(side: Side, text: String) -> Self {
        Self {
            mark: Mark::Fits,
            ..Self::only(side, text)
        }
    }

    pub(crate) fn text(&self, side: Side) -> &str {
        match side {
            Side::Expected => &self.expected,
            Side::Actual => &self.actual,
        }
    }
}

/// How many columns a text needs. Names of types and effects are ASCII (LEX-07, LEX-08), so each
/// character needs one.
pub(crate) fn width(text: &str) -> usize {
    text.chars().count()
}

/// The lines of a difference, each at most `limit` columns wide where that is possible. If it is
/// too long for one line, long parts that are the same on both sides are shortened.
pub(crate) fn lines(part: &Part, limit: usize) -> Vec<Line> {
    let mut layout = Layout {
        lines: vec![Line::default()],
        limit,
    };
    if flat_width(part) > limit {
        layout.place(&shortened(part), 0);
    } else {
        layout.place(part, 0);
    }
    layout.lines
}

/// The same, where `...` stands for what is in the brackets of a long part that is the same on both
/// sides, because it does not help to find the difference.
fn shortened(part: &Part) -> Part {
    match part {
        Part::Same(text) => Part::Same(without_brackets(text)),
        Part::Sequence(parts) => Part::Sequence(parts.iter().map(shortened).collect()),
        Part::List(list) => Part::List(List {
            open: list.open.clone(),
            items: list
                .items
                .iter()
                .map(|item| Item {
                    only: item.only,
                    part: match item.only {
                        Some(_) => item.part.clone(),
                        None => shortened(&item.part),
                    },
                })
                .collect(),
            close: list.close.clone(),
        }),
        Part::Changed { .. } | Part::Fits { .. } | Part::Only(..) => part.clone(),
    }
}

/// `Map[...]` for `Map[String, Array[Order]]`, if that is long.
fn without_brackets(text: &str) -> String {
    const LONG: usize = 20;
    if width(text) <= LONG {
        return text.to_owned();
    }
    let mut short = String::new();
    let mut depth = 0_usize;
    let mut has_left_out = false;
    for c in text.chars() {
        if matches!(c, ')' | ']') {
            depth = depth.saturating_sub(1);
            if depth == 0 && has_left_out {
                short.push_str("...");
                has_left_out = false;
            }
        }
        if depth == 0 {
            short.push(c);
        } else {
            has_left_out = true;
        }
        if matches!(c, '(' | '[') {
            depth += 1;
        }
    }
    short
}

struct Layout {
    lines: Vec<Line>,
    limit: usize,
}

impl Layout {
    fn push(&mut self, piece: Piece) {
        if piece.expected.is_empty() && piece.actual.is_empty() {
            return;
        }
        let Some(line) = self.lines.last_mut() else {
            return;
        };
        // Pieces with the same mark next to each other are one piece, marked as one.
        match line.pieces.last_mut() {
            Some(last) if last.mark == piece.mark && is_joined(piece.mark) => {
                last.expected.push_str(&piece.expected);
                last.actual.push_str(&piece.actual);
            }
            Some(_) | None => line.pieces.push(piece),
        }
    }

    fn new_line(&mut self, indent: usize) {
        self.lines.push(Line {
            indent,
            pieces: Vec::new(),
        });
    }

    /// The width of the last line so far.
    fn current(&self) -> (usize, usize) {
        let Some(line) = self.lines.last() else {
            return (0, 0);
        };
        let pieces = line.pieces.iter();
        let used = pieces.map(|piece| width(&piece.expected).max(width(&piece.actual)));
        (line.indent, line.indent + used.sum::<usize>())
    }

    /// Adds `part` to the last line, and breaks its lists over lines if the line would get longer
    /// than the limit with `tail`, the width of what comes after it on the line.
    fn place(&mut self, part: &Part, tail: usize) {
        match part {
            Part::Same(text) => self.push(Piece::same(text)),
            Part::Changed { expected, actual } => self.push(Piece {
                expected: expected.clone(),
                actual: actual.clone(),
                mark: Mark::Changed,
            }),
            Part::Fits { expected, actual } => self.push(Piece {
                expected: expected.clone(),
                actual: actual.clone(),
                mark: Mark::Fits,
            }),
            Part::Only(side, text) => self.push(Piece::only(*side, text.clone())),
            Part::Sequence(parts) => {
                for (index, part) in parts.iter().enumerate() {
                    let after = parts.iter().skip(index + 1).map(flat_width);
                    self.place(part, tail + after.sum::<usize>());
                }
            }
            Part::List(list) => {
                let (indent, used) = self.current();
                if used + flat_width(part) + tail <= self.limit {
                    self.flat(list);
                } else {
                    self.broken(list, indent);
                }
            }
        }
    }

    /// A list on the current line.
    fn flat(&mut self, list: &List) {
        self.push(Piece::same(&list.open));
        // Whether an item before is on the side of what is needed, and on the other side.
        let (mut expected_before, mut actual_before) = (false, false);
        for item in &list.items {
            let (expected, actual) = (is_on(item, Side::Expected), is_on(item, Side::Actual));
            let is_optional = matches!(item.part, Part::Fits { .. });
            let one = |side| {
                if is_optional {
                    Piece::fits(side, ", ".to_owned())
                } else {
                    Piece::only(side, ", ".to_owned())
                }
            };
            let separator = match (expected && expected_before, actual && actual_before) {
                (true, true) => Some(Piece::same(", ")),
                (true, false) => Some(one(Side::Expected)),
                (false, true) => Some(one(Side::Actual)),
                (false, false) => None,
            };
            if let Some(separator) = separator {
                self.push(separator);
            }
            self.item(item, 0);
            expected_before |= expected;
            actual_before |= actual;
        }
        self.push(Piece::same(&list.close));
    }

    /// A list with each item on a line of its own, and a comma after each.
    fn broken(&mut self, list: &List, indent: usize) {
        self.push(Piece::same(&list.open));
        for item in &list.items {
            self.new_line(indent + 2);
            self.item(item, 1);
            self.push(match item.only {
                Some(side) => Piece::only(side, ",".to_owned()),
                None => Piece::same(","),
            });
        }
        self.new_line(indent);
        self.push(Piece::same(&list.close));
    }

    fn item(&mut self, item: &Item, tail: usize) {
        match item.only {
            // One that the other side may leave out.
            Some(side) if matches!(item.part, Part::Fits { .. }) => {
                self.push(Piece::fits(side, item.part.text(side)));
            }
            Some(side) => self.push(Piece::only(side, item.part.text(side))),
            None => self.place(&item.part, tail),
        }
    }
}

/// Whether pieces with this mark that are next to each other are joined.
fn is_joined(mark: Mark) -> bool {
    match mark {
        Mark::Same | Mark::Only(_) => true,
        // Two different parts next to each other are marked as two.
        Mark::Changed | Mark::Fits => false,
    }
}

fn is_on(item: &Item, side: Side) -> bool {
    item.only.is_none_or(|only| only == side)
}

/// The width of a part on one line.
fn flat_width(part: &Part) -> usize {
    width(&part.text(Side::Expected)).max(width(&part.text(Side::Actual)))
}
