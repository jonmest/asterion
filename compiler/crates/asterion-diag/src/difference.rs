//! Two things that should be the same, such as two types, with the parts in which they differ.

/// What is needed and what there is, as text and in parts, so that a message can show the two
/// under each other with the different parts marked (ARC-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Difference {
    /// What is needed, as one text.
    pub expected: String,
    /// What there is, as one text.
    pub actual: String,
    /// The name that the code writes for what is needed, if it is another one, as an alias.
    pub expected_name: Option<String>,
    /// Both, in parts that are the same or different.
    pub parts: Part,
}

/// Which of the two sides something is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// What is needed.
    Expected,
    /// What there is.
    Actual,
}

/// A part of both texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// The same text on both sides.
    Same(String),
    /// Different texts, where the difference is the problem.
    Changed {
        /// The text of what is needed.
        expected: String,
        /// The text of what there is.
        actual: String,
    },
    /// Different texts that are not a problem, such as a function with fewer effects than
    /// allowed.
    Fits {
        /// The text of what is needed.
        expected: String,
        /// The text of what there is.
        actual: String,
    },
    /// Text that only one side has.
    Only(Side, String),
    /// Parts one after the other.
    Sequence(Vec<Part>),
    /// Items in brackets, separated by commas, as the parameters of a function. When a line would
    /// be too long, each item goes on a line of its own.
    List(List),
}

/// Items in brackets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// The text before the first item, such as `fn(`.
    pub open: String,
    /// The items.
    pub items: Vec<Item>,
    /// The text after the last item, such as `)`.
    pub close: String,
}

/// An item of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The side that has the item, or `None` if both have it.
    pub only: Option<Side>,
    /// The item.
    pub part: Part,
}

impl Difference {
    /// The two sides of `parts`, where `expected_name` is a name that the code writes for what is
    /// needed.
    #[must_use]
    pub fn new(parts: Part, expected_name: Option<String>) -> Self {
        Self {
            expected: parts.text(Side::Expected),
            actual: parts.text(Side::Actual),
            expected_name,
            parts,
        }
    }
}

impl Part {
    /// The text of one side.
    #[must_use]
    pub fn text(&self, side: Side) -> String {
        let mut text = String::new();
        self.write(side, &mut text);
        text
    }

    fn write(&self, side: Side, out: &mut String) {
        match self {
            Self::Same(text) => out.push_str(text),
            Self::Changed { expected, actual } | Self::Fits { expected, actual } => {
                out.push_str(match side {
                    Side::Expected => expected,
                    Side::Actual => actual,
                });
            }
            Self::Only(only, text) => {
                if *only == side {
                    out.push_str(text);
                }
            }
            Self::Sequence(parts) => {
                for part in parts {
                    part.write(side, out);
                }
            }
            Self::List(list) => list.write(side, out),
        }
    }

    /// Whether the two sides differ in a way that is a problem.
    #[must_use]
    pub fn is_changed(&self) -> bool {
        match self {
            Self::Same(_) | Self::Fits { .. } => false,
            Self::Changed { .. } | Self::Only(..) => true,
            Self::Sequence(parts) => parts.iter().any(Self::is_changed),
            Self::List(list) => list
                .items
                .iter()
                .any(|item| item.only.is_some() || item.part.is_changed()),
        }
    }
}

impl List {
    fn write(&self, side: Side, out: &mut String) {
        out.push_str(&self.open);
        let mut is_first = true;
        for item in &self.items {
            if item.only.is_some_and(|only| only != side) {
                continue;
            }
            if !is_first {
                out.push_str(", ");
            }
            is_first = false;
            item.part.write(side, out);
        }
        out.push_str(&self.close);
    }
}
