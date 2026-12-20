//! Values from outside, where they came in, and whether the code looked at them (TYP-65).

use asterion_span::{ItemId, Symbol, UnorderedMap};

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
    parent: Option<(OriginId, Edge)>,
    looked: Looked,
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
        if pieces.any(|origin| matches!(origin.parent, Some((_, Edge::Pieces)))) {
            return Taint::default();
        }
        self.made(taint, step, Edge::Measure)
    }

    /// The pieces of the text `taint`.
    pub(crate) fn pieces(&mut self, taint: &Taint, step: Step) -> Taint {
        self.made(taint, step, Edge::Pieces)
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
            parent: Some((parent, edge)),
            looked: Looked::No,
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
                    Some((parent, Edge::Measure)) => Some(parent),
                    Some((_, Edge::Part | Edge::Pieces)) | None => None,
                };
            }
        }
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

    /// Where the value entered the function, if it is from outside and nobody looked at it.
    pub(crate) fn unchecked(&self, taint: &Taint) -> Vec<Root> {
        let ids: Vec<OriginId> = taint.all().collect();
        if ids.iter().any(|id| self.is_looked_at(*id)) {
            return Vec::new();
        }
        let origins = ids.iter().filter_map(|id| self.all.get(id.0));
        let mut roots = Vec::new();
        for origin in origins {
            if !roots.contains(&origin.root) {
                roots.push(origin.root);
            }
        }
        roots
    }
}

impl Taint {
    fn of(id: OriginId) -> Self {
        Self {
            origins: vec![id],
            parts: Vec::new(),
        }
    }

    /// A record or tuple that the code built from these parts.
    pub(crate) fn parts(parts: impl IntoIterator<Item = (Step, Self)>) -> Self {
        let parts = parts.into_iter().filter(|(_, taint)| !taint.is_clean());
        let parts = parts.map(|(step, taint)| PartTaint { step, taint });
        Self {
            origins: Vec::new(),
            parts: parts.collect(),
        }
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
        }
    }

    /// A value that is this one or `other`.
    #[must_use]
    pub(crate) fn with(mut self, other: &Self) -> Self {
        for id in &other.origins {
            if !self.origins.contains(id) {
                self.origins.push(*id);
            }
        }
        self.origins.sort_unstable();
        self.parts.extend(other.parts.iter().cloned());
        self
    }

    /// The same value with `step` replaced by `taint`, as `{ record with field: value }` makes.
    #[must_use]
    pub(crate) fn replaced(mut self, step: Step, taint: Self) -> Self {
        self.parts.retain(|part| part.step != step);
        if !taint.is_clean() {
            self.parts.push(PartTaint { step, taint });
        }
        self
    }

    fn all(&self) -> impl Iterator<Item = OriginId> + '_ {
        let parts = self
            .parts
            .iter()
            .flat_map(|part| part.taint.all().collect::<Vec<_>>());
        self.origins.iter().copied().chain(parts)
    }
}
