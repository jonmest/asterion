//! Values from outside, where they came in, and whether the code looked at them (TYP-65).

use std::rc::Rc;

use asterion_span::{ItemId, Symbol, UnorderedMap};

use crate::warnings::outside::possible::{Condition, NumberId};
use crate::warnings::outside::table::Source;

/// One value from outside, counted from zero within one function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct OriginId(usize);

/// Where a value from outside entered the function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Root {
    /// It came from outside the program here.
    Source(Source),
    /// It is a parameter of the function, at this position.
    Parameter(usize),
}

/// How a value was taken from another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Step {
    Field(Symbol),
    Element(u32),
    /// An element of an array or a list.
    Item,
    /// The result of a function, with the text that was written as its first argument, if any.
    Call(ItemId, Option<Symbol>),
}

/// Whether the code compared a value, or a value calculated from it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Looked {
    Yes,
    No,
}

/// What a comparison of a value with something that is not known leaves in doubt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Doubt {
    None,
    /// Which numbers it can be: it was compared with a number that is not written in the code.
    Numbers,
    /// The same, and how large it can be: a function said something about it.
    All,
}

/// The way from a value to one that was taken from it.
pub(crate) type Path = Vec<Taken>;

/// One step on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Taken {
    step: Step,
    edge: Edge,
}

/// How a value was made from the one it was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Edge {
    /// It is a part, such as a field of a request. Looking at it says nothing about the others.
    Part,
    /// It measures the whole, as a length does. Looking at it looks at the whole.
    Measure,
    /// It is the pieces of a text, as `split` gives them, of which there is always one at least.
    Pieces,
}

#[derive(Debug, Clone, Copy)]
struct Origin {
    root: Root,
    parent: Option<(OriginId, Taken)>,
    looked: Looked,
    doubt: Doubt,
}

/// The values from outside of one function.
#[derive(Default)]
pub(crate) struct Origins {
    all: Vec<Origin>,
    children: UnorderedMap<(OriginId, Step), OriginId>,
}

/// The values from outside that a value is made of. The origins are those of the whole value,
/// and `parts` adds those of the fields and elements of a record or tuple that the code built.
#[derive(Debug, Clone, Default)]
pub(crate) struct Taint {
    origins: Vec<OriginId>,
    parts: Vec<PartTaint>,
    /// If it is a whole number, or has one in a `Result` or an `Option`: it is one of these. Empty if
    /// nobody asked yet, or if it is a number of the program that is not known.
    pub(crate) numbers: Vec<NumberId>,
    /// If it is a `Bool`, a `Result`, or an `Option`: what is known where it is `true`, `Ok`, or
    /// `Some`, and where it is not.
    pub(crate) condition: Option<Rc<Condition>>,
    pub(crate) size: Size,
}

/// What is known about the length of an array.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Size {
    #[default]
    Unknown,
    /// The value is an array with so many elements.
    Elements(usize),
    /// The value is the length of something.
    IsLength,
}

#[derive(Debug, Clone)]
struct PartTaint {
    step: Step,
    taint: Taint,
}

impl Origins {
    /// A new value from outside.
    pub(crate) fn root(&mut self, root: Root) -> Taint {
        let id = OriginId(self.all.len());
        self.all.push(Origin {
            root,
            parent: None,
            looked: Looked::No,
            doubt: Doubt::None,
        });
        Taint::of(id)
    }

    /// The part of `taint` that `step` takes. The same step from the same value is the same value.
    pub(crate) fn take(&mut self, taint: &Taint, step: Step) -> Taint {
        self.made(taint, step, Edge::Part)
    }

    /// A measure of `taint`, such as its length. The number of pieces of a text is never 0, and
    /// is left out.
    pub(crate) fn measure(&mut self, taint: &Taint, step: Step) -> Taint {
        let mut pieces = taint.origins.iter().filter_map(|id| self.all.get(id.0));
        if pieces.any(|origin| origin.edge() == Some(Edge::Pieces)) {
            return Taint::default();
        }
        self.made(taint, step, Edge::Measure)
    }

    /// The pieces of the text `taint`.
    pub(crate) fn pieces(&mut self, taint: &Taint, step: Step) -> Taint {
        self.made(taint, step, Edge::Pieces)
    }

    /// What is at the end of `path` from `taint`.
    pub(crate) fn follow(&mut self, taint: &Taint, path: &[Taken]) -> Taint {
        let start = taint.clone();
        path.iter()
            .fold(start, |at, taken| self.made(&at, taken.step, taken.edge))
    }

    /// Where the value entered the function, and the way from there to it.
    pub(crate) fn path(&self, id: OriginId) -> Option<(Root, Path)> {
        let mut path = Vec::new();
        let mut at = self.all.get(id.0)?;
        while let Some((parent, taken)) = at.parent {
            path.push(taken);
            at = self.all.get(parent.0)?;
        }
        path.reverse();
        Some((at.root, path))
    }

    /// The values that something about their numbers was left in doubt about.
    pub(crate) fn doubted(&self) -> impl Iterator<Item = (OriginId, Doubt)> + '_ {
        let all = self.all.iter().enumerate();
        let doubted = all.filter(|(_, origin)| origin.doubt != Doubt::None);
        doubted.map(|(index, origin)| (OriginId(index), origin.doubt))
    }

    fn made(&mut self, taint: &Taint, step: Step, edge: Edge) -> Taint {
        let mut found = Taint::default();
        for parent in &taint.origins {
            let child = match self.children.get(&(*parent, step)) {
                Some(child) => *child,
                None => self.child(*parent, edge, step),
            };
            found = found.with(&Taint::of(child));
        }
        let parts = taint.parts.iter().filter(|part| part.step == step);
        for part in parts {
            found = found.with(&part.taint);
        }
        found
    }

    fn child(&mut self, parent: OriginId, edge: Edge, step: Step) -> OriginId {
        let id = OriginId(self.all.len());
        let root = self
            .all
            .get(parent.0)
            .map_or(Root::Parameter(0), |origin| origin.root);
        self.all.push(Origin {
            root,
            parent: Some((parent, Taken { step, edge })),
            looked: Looked::No,
            doubt: Doubt::None,
        });
        self.children.insert((parent, step), id);
        id
    }

    /// Notes that the code compared the value, and the values that it measures.
    pub(crate) fn look(&mut self, taint: &Taint) {
        for id in taint.all() {
            let mut next = Some(id);
            while let Some(id) = next {
                let Some(origin) = self.all.get_mut(id.0) else {
                    break;
                };
                origin.looked = Looked::Yes;
                next = match origin.parent {
                    Some((parent, taken)) if taken.edge == Edge::Measure => Some(parent),
                    Some(_) | None => None,
                };
            }
        }
    }

    /// Notes that a comparison of the value leaves something in doubt.
    pub(crate) fn leave_in_doubt(&mut self, id: OriginId, doubt: Doubt) {
        if let Some(origin) = self.all.get_mut(id.0) {
            origin.doubt = origin.doubt.max(doubt);
        }
    }

    /// The same for everything in `taint`.
    pub(crate) fn leave_all_in_doubt(&mut self, taint: &Taint, doubt: Doubt) {
        for id in taint.all() {
            self.leave_in_doubt(id, doubt);
        }
    }

    /// What is in doubt about the value, or about one that it was taken from.
    pub(crate) fn doubt(&self, id: OriginId) -> Doubt {
        let mut most = Doubt::None;
        let mut next = Some(id);
        while let Some(origin) = next.and_then(|id| self.all.get(id.0)) {
            most = most.max(origin.doubt);
            next = origin.parent.map(|(parent, _)| parent);
        }
        most
    }

    /// Whether the value is the length of another one.
    pub(crate) fn is_length(&self, id: OriginId) -> bool {
        let origin = self.all.get(id.0);
        origin.is_some_and(|origin| origin.edge() == Some(Edge::Measure))
    }

    /// Whether the code compared the value or one that it was taken from.
    fn is_looked_at(&self, id: OriginId) -> bool {
        let mut next = Some(id);
        while let Some(id) = next {
            let Some(origin) = self.all.get(id.0) else {
                return false;
            };
            if origin.looked == Looked::Yes {
                return true;
            }
            next = origin.parent.map(|(parent, _)| parent);
        }
        false
    }

    /// Whether the code compared something in the value, or something that it was taken from.
    pub(crate) fn is_compared(&self, taint: &Taint) -> bool {
        taint.all().any(|id| self.is_looked_at(id))
    }

    /// The same, or something that was taken from it.
    pub(crate) fn is_compared_somewhere(&self, taint: &Taint) -> bool {
        let is_in = |id: OriginId| {
            let mut next = Some(id);
            while let Some(id) = next {
                if taint.all().any(|other| other == id) {
                    return true;
                }
                let origin = self.all.get(id.0);
                next = origin
                    .and_then(|origin| origin.parent)
                    .map(|(parent, _)| parent);
            }
            false
        };
        let mut looked = self.all.iter().enumerate();
        self.is_compared(taint)
            || looked.any(|(index, origin)| origin.looked == Looked::Yes && is_in(OriginId(index)))
    }

    /// Where the value entered the function, if it is from outside.
    pub(crate) fn roots(&self, taint: &Taint) -> Vec<Root> {
        let origins = taint.all().filter_map(|id| self.all.get(id.0));
        let mut roots = Vec::new();
        for origin in origins {
            if !roots.contains(&origin.root) {
                roots.push(origin.root);
            }
        }
        roots
    }
}

impl Origin {
    fn edge(&self) -> Option<Edge> {
        self.parent.map(|(_, taken)| taken.edge)
    }
}

impl Taint {
    fn of(id: OriginId) -> Self {
        Self {
            origins: vec![id],
            ..Self::default()
        }
    }

    /// A number that is written in the code, or calculated from such ones.
    pub(crate) fn number(number: NumberId) -> Self {
        Self::default().with_number(number)
    }

    /// The same value, which is this number.
    pub(crate) fn with_number(mut self, number: NumberId) -> Self {
        self.numbers = vec![number];
        self
    }

    /// A value of the program about which this is known.
    pub(crate) fn condition(condition: Condition) -> Self {
        Self::default().with_condition(condition)
    }

    /// The same value, about which this is known as well.
    pub(crate) fn with_condition(mut self, condition: Condition) -> Self {
        self.condition = Some(Rc::new(condition));
        self
    }

    /// What is known where it is `true`, `Ok`, or `Some`, and where it is not.
    pub(crate) fn known(&self) -> Condition {
        let condition = self.condition.as_deref();
        condition.cloned().unwrap_or_default()
    }

    /// The values from outside that it was made of, without those in its parts.
    pub(crate) fn origins(&self) -> &[OriginId] {
        &self.origins
    }

    /// A record or tuple that the code built from these parts.
    pub(crate) fn parts(parts: impl IntoIterator<Item = (Step, Self)>) -> Self {
        let parts = parts.into_iter().filter(|(_, taint)| !taint.is_clean());
        let parts = parts.map(|(step, taint)| PartTaint { step, taint });
        Self {
            parts: parts.collect(),
            ..Self::default()
        }
    }

    /// The same number without where it is from.
    pub(crate) fn without_origins(mut self) -> Self {
        self.origins = Vec::new();
        self.parts = Vec::new();
        self
    }

    pub(crate) fn is_clean(&self) -> bool {
        self.origins.is_empty() && self.parts.is_empty()
    }

    /// Every value from outside in this value, as one value, as a sum of numbers is.
    pub(crate) fn whole(&self) -> Self {
        let mut origins: Vec<OriginId> = self.all().collect();
        origins.sort_unstable();
        origins.dedup();
        Self {
            origins,
            parts: Vec::new(),
            numbers: self.numbers.clone(),
            condition: None,
            size: self.size,
        }
    }

    /// A value that is this one or `other`.
    #[must_use]
    pub(crate) fn with(mut self, other: &Self) -> Self {
        if self.is_nothing() {
            return other.clone();
        }
        if other.is_nothing() {
            return self;
        }
        self.condition = None;
        if self.size != other.size {
            self.size = Size::Unknown;
        }
        for number in &other.numbers {
            if !self.numbers.contains(number) {
                self.numbers.push(*number);
            }
        }
        for id in &other.origins {
            if !self.origins.contains(id) {
                self.origins.push(*id);
            }
        }
        self.origins.sort_unstable();
        self.parts.extend(other.parts.iter().cloned());
        self
    }

    /// The same value with `step` replaced by `taint`, as `{ ..record, field: value }` makes.
    #[must_use]
    pub(crate) fn replaced(mut self, step: Step, taint: Self) -> Self {
        self.parts.retain(|part| part.step != step);
        if !taint.is_clean() {
            self.parts.push(PartTaint { step, taint });
        }
        self
    }

    /// Whether nothing is known about it at all.
    fn is_nothing(&self) -> bool {
        self.is_clean()
            && self.numbers.is_empty()
            && self.condition.is_none()
            && self.size == Size::Unknown
    }

    pub(crate) fn all(&self) -> impl Iterator<Item = OriginId> + '_ {
        let parts = self
            .parts
            .iter()
            .flat_map(|part| part.taint.all().collect::<Vec<_>>());
        self.origins.iter().copied().chain(parts)
    }
}
