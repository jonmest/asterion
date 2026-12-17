//! Finds values that no pattern of a list fits, and patterns that add nothing to those before them.
//!
//! A row is the list of patterns that an arm compares with a list of values. At first, that list has
//! one value. Looking at its first value replaces it by what is inside of it. A list of patterns is
//! useful if it fits values that no row before it fits. A `match` forgets a value if `_` after its
//! last arm would be useful. (Maranget, "Warnings for pattern matching", 2007)

use std::iter;

use asterion_resolve::{Primitive, Sign, TypeDefinition};
use asterion_span::{ItemId, Symbol};

use crate::checked::Creator;
use crate::code::constructors;
use crate::code::constructors::Content;
use crate::context::{Context, List};
use crate::types::limits::{MATCH_DEPTH, MATCH_STEPS};
use crate::types::ty::{Ty, TyId, Types};

/// When an arm is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Counts {
    /// Always when its pattern fits.
    Always,
    /// Only if a condition is true as well (EXP-16).
    Sometimes,
}

/// A pattern without variables and names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Shape {
    /// `_`
    Any,
    One(Head, Vec<Shape>),
    Or(Vec<Shape>),
}

/// What a value is, apart from the values inside of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Head {
    /// A tuple, or another value whose type has only one kind of value.
    Tuple,
    Creator(Creator),
    Bool(bool),
    Integer(i128),
    Char(char),
    Text(Symbol),
    /// A number with a fraction, by its digits.
    Float(Sign, Symbol),
}

/// The analysis reached its limit (ARC-20).
pub(crate) struct TooComplex;

type Row<'shape> = Vec<&'shape Shape>;

/// The result of the analysis.
pub(crate) struct Findings {
    /// The positions of the patterns that are never used.
    pub(crate) unused: Vec<usize>,
    /// Examples of values that no pattern fits.
    pub(crate) forgotten: Vec<Shape>,
}

/// How many forgotten values a message lists.
const EXAMPLES: usize = 3;

/// The analysis of one [`Choice`].
pub(crate) struct Coverage<'program, 'types> {
    pub(crate) context: Context<'program>,
    /// The declaration that contains the patterns.
    pub(crate) item: ItemId,
    pub(crate) types: &'types mut Types,
    pub(crate) steps: usize,
}

/// What a list of patterns is compared with.
#[derive(Clone, Copy)]
struct Table<'shape> {
    rows: &'shape [Row<'shape>],
    /// The types of the values that each row fits.
    types: &'shape [TyId],
    /// How many tables led to this one.
    depth: usize,
}

impl Coverage<'_, '_> {
    /// Finds the positions of the patterns that are never used, and values that none of them fits.
    pub(crate) fn examine(
        &mut self,
        shapes: &[(Shape, Counts)],
        ty: TyId,
    ) -> Result<Findings, TooComplex> {
        let mut rows: Vec<Row<'_>> = Vec::new();
        let mut unused = Vec::new();
        for (index, (shape, counts)) in shapes.iter().enumerate() {
            let table = Table {
                rows: &rows,
                types: &[ty],
                depth: 0,
            };
            if self.useful(table, &[shape])?.is_none() {
                unused.push(index);
            }
            if *counts == Counts::Always {
                rows.push(vec![shape]);
            }
        }
        let mut forgotten: Vec<Shape> = Vec::new();
        while forgotten.len() < EXAMPLES {
            let mut all = rows.clone();
            all.extend(forgotten.iter().map(|shape| vec![shape]));
            let table = Table {
                rows: &all,
                types: &[ty],
                depth: 0,
            };
            let Some(example) = self.useful(table, &[&Shape::Any])? else {
                break;
            };
            forgotten.extend(example);
        }
        Ok(Findings { unused, forgotten })
    }

    /// Finds values that fit `query` but no row of the table.
    fn useful(
        &mut self,
        table: Table<'_>,
        query: &[&Shape],
    ) -> Result<Option<Vec<Shape>>, TooComplex> {
        let Table { rows, types, depth } = table;
        self.steps += 1 + rows.len();
        if self.steps > MATCH_STEPS || depth > MATCH_DEPTH {
            return Err(TooComplex);
        }
        let (Some((first, rest)), Some((ty, other_types))) =
            (query.split_first(), types.split_first())
        else {
            return Ok(rows.is_empty().then(Vec::new));
        };
        match first {
            Shape::Or(alternatives) => {
                for alternative in alternatives {
                    let query: Vec<_> = [alternative].into_iter().chain(rest.to_vec()).collect();
                    let deeper = Table {
                        depth: depth + 1,
                        ..table
                    };
                    let found = self.useful(deeper, &query)?;
                    if found.is_some() {
                        return Ok(found);
                    }
                }
                Ok(None)
            }
            Shape::One(head, parts) => {
                let parts = parts.iter().collect();
                self.inside(table, *head, parts, rest)
            }
            Shape::Any => {
                let mut used = Vec::new();
                for row in rows {
                    heads(row.first().copied(), &mut used);
                }
                let all = self.heads_of(*ty);
                let missing = all
                    .as_ref()
                    .map(|all| all.iter().find(|head| !used.contains(head)));
                if let (Some(all), Some(None)) = (&all, missing) {
                    return self.in_each(table, all, rest);
                }
                let others: Vec<_> = rows.iter().filter_map(|row| without_first(row)).collect();
                let others = Table {
                    rows: &others,
                    types: other_types,
                    depth: depth + 1,
                };
                let found = self.useful(others, rest)?;
                let example = match missing.flatten() {
                    // Everything is forgotten, so there is no reason to name one part of it.
                    Some(head) if !used.is_empty() || depth == 0 => {
                        let parts = vec![Shape::Any; self.parts(*head, *ty).len()];
                        Shape::One(*head, parts)
                    }
                    _ => Shape::Any,
                };
                Ok(found.map(|found| [example].into_iter().chain(found).collect()))
            }
        }
    }

    /// Like [`Self::useful`], for a first value that can be any of `heads`.
    fn in_each(
        &mut self,
        table: Table<'_>,
        heads: &[Head],
        rest: &[&Shape],
    ) -> Result<Option<Vec<Shape>>, TooComplex> {
        for head in heads {
            let parts = table.types.first().map(|ty| self.parts(*head, *ty));
            let parts = vec![&Shape::Any; parts.unwrap_or_default().len()];
            let found = self.inside(table, *head, parts, rest)?;
            if found.is_some() {
                return Ok(found);
            }
        }
        Ok(None)
    }

    /// Like [`Self::useful`], for a first value that is known to be `head` with `parts` inside.
    fn inside(
        &mut self,
        table: Table<'_>,
        head: Head,
        parts: Row<'_>,
        rest: &[&Shape],
    ) -> Result<Option<Vec<Shape>>, TooComplex> {
        let Some((ty, other_types)) = table.types.split_first() else {
            return Ok(None);
        };
        let count = parts.len();
        let mut inner_types = self.parts(head, *ty);
        inner_types.extend(other_types);
        let mut inner_rows = Vec::new();
        for row in table.rows {
            if let Some((first, rest)) = row.split_first() {
                open(first, rest, head, count, &mut inner_rows);
            }
        }
        let query: Vec<_> = parts.into_iter().chain(rest.iter().copied()).collect();
        let inner = Table {
            rows: &inner_rows,
            types: &inner_types,
            depth: table.depth + 1,
        };
        let found = self.useful(inner, &query)?;
        Ok(found.map(|mut found| {
            let others = found.split_off(count.min(found.len()));
            let first = Shape::One(head, found);
            [first].into_iter().chain(others).collect()
        }))
    }

    /// Whether patterns here can look into a type. Every module can look into lists.
    fn is_open(&self, item: ItemId) -> bool {
        let list = self.context.list().map(|list| list.item);
        self.context.is_open(item, self.item) || list == Some(item)
    }

    /// Everything that a value of a type can be, if that is a short list.
    fn heads_of(&mut self, ty: TyId) -> Option<Vec<Head>> {
        let mut heads = self.declared_heads(ty)?;
        // Nothing can contain a value that does not exist, such as the `Err` of `Result[T, Never]`.
        heads.retain(|head| {
            let parts = self.parts(*head, ty);
            let mut parts = parts.iter().map(|part| self.types.get(*part));
            !parts.any(|part| *part == Ty::Primitive(Primitive::Never))
        });
        Some(heads)
    }

    fn declared_heads(&self, ty: TyId) -> Option<Vec<Head>> {
        match self.types.get(ty) {
            Ty::Primitive(Primitive::Bool) => Some(vec![Head::Bool(true), Head::Bool(false)]),
            Ty::Primitive(Primitive::Never) => Some(Vec::new()),
            Ty::Tuple(_) => Some(vec![Head::Tuple]),
            // Patterns look at an array as if it were a list.
            Ty::Array(_) => {
                let List { item, empty, link } = self.context.list()?;
                let creator = |variant| {
                    let variant = Some(variant);
                    Head::Creator(Creator { item, variant })
                };
                Some(vec![creator(empty), creator(link)])
            }
            Ty::Named(item, _) if self.is_open(*item) => {
                let creator = |variant| {
                    let item = *item;
                    Head::Creator(Creator { item, variant })
                };
                match self.context.declared(*item)?.definition {
                    TypeDefinition::Sum(variants) => {
                        let names = variants.iter().map(|variant| variant.name);
                        Some(names.map(|name| creator(Some(name))).collect())
                    }
                    TypeDefinition::Record(_) | TypeDefinition::Wrapper(_) => {
                        Some(vec![creator(None)])
                    }
                    TypeDefinition::Alias(_) => None,
                }
            }
            Ty::Named(..)
            | Ty::Primitive(_)
            | Ty::Error(_)
            | Ty::Param(_)
            | Ty::Associated(_)
            | Ty::Function(_)
            | Ty::Row(_)
            | Ty::Effect(..)
            | Ty::Variable(_) => None,
        }
    }

    /// The types of the values inside of a value.
    fn parts(&mut self, head: Head, ty: TyId) -> Vec<TyId> {
        match (head, self.types.get(ty).clone()) {
            (Head::Tuple, Ty::Tuple(parts)) => parts.into(),
            (Head::Creator(creator), Ty::Array(element)) => {
                let list = self.context.list();
                let is_link = list.is_some_and(|list| creator.variant == Some(list.link));
                if is_link {
                    vec![element, ty]
                } else {
                    Vec::new()
                }
            }
            (Head::Creator(creator), Ty::Named(_, arguments)) => {
                match constructors::content(creator, &arguments, self.context, self.types) {
                    Some(Content::Positional(parts)) => parts.into(),
                    Some(Content::Labeled(fields)) => fields.iter().map(|field| field.ty).collect(),
                    Some(Content::Nothing) | None => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }
}

/// Collects what a pattern looks for.
fn heads(shape: Option<&Shape>, found: &mut Vec<Head>) {
    match shape {
        None | Some(Shape::Any) => {}
        Some(Shape::One(head, _)) => {
            if !found.contains(head) {
                found.push(*head);
            }
        }
        Some(Shape::Or(alternatives)) => {
            for alternative in alternatives {
                heads(Some(alternative), found);
            }
        }
    }
}

/// The rest of a row that fits every first value.
fn without_first<'shape>(row: &Row<'shape>) -> Option<Row<'shape>> {
    let (first, rest) = row.split_first()?;
    fits_all(first).then(|| rest.to_vec())
}

fn fits_all(shape: &Shape) -> bool {
    match shape {
        Shape::Any => true,
        Shape::One(..) => false,
        Shape::Or(alternatives) => alternatives.iter().any(fits_all),
    }
}

/// Adds what a row says about the values inside of a first value that is `head`.
fn open<'shape>(
    first: &'shape Shape,
    rest: &[&'shape Shape],
    head: Head,
    count: usize,
    rows: &mut Vec<Row<'shape>>,
) {
    match first {
        Shape::Any => {
            let parts = iter::repeat_n(&Shape::Any, count);
            rows.push(parts.chain(rest.iter().copied()).collect());
        }
        Shape::One(other, parts) => {
            if *other == head {
                rows.push(parts.iter().chain(rest.iter().copied()).collect());
            }
        }
        Shape::Or(alternatives) => {
            for alternative in alternatives {
                open(alternative, rest, head, count, rows);
            }
        }
    }
}
