//! Finds declarations that refer to themselves with ever-growing type arguments (TYP-32).
//!
//! Every type parameter is a point in a graph. There is an edge from a parameter `T` of `f` to a
//! parameter `U` of `g` if `f` uses `g` and the argument for `U` mentions `T`. If `T` is only a
//! part of that argument, as in `List[T]`, the edge grows. Types grow without end exactly if there
//! is a cycle with an edge that grows. Such a cycle can contain several modules, because a type can
//! have its implementation in a module that others do not import.

use std::collections::{BTreeMap, BTreeSet};
use std::slice;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::{ParamId, SignatureKind};
use asterion_span::{ItemId, NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::Checked;
use crate::context::Context;
use crate::program::links;
use crate::program::links::Link;
use crate::traits::contents;
use crate::traits::contents::Source as Contained;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{Source, Written};
use crate::{checker, declaration};

/// A type parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    /// The position of its declaration in the program.
    item: usize,
    /// Its own position in the declaration.
    parameter: usize,
}

/// Where a type argument mentions a type parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mention {
    /// The argument is the parameter itself.
    Whole,
    /// The parameter is a part of the argument, as in `List[T]`.
    Part,
}

struct Edge {
    from: Point,
    to: Point,
    grows: bool,
    /// Where the declaration of `from` uses that of `to`.
    place: Location,
}

/// Reports declarations that refer to themselves with ever-growing type arguments. `items` are all
/// declarations of the program.
pub fn endless_types<'program>(
    items: &[ItemId],
    context: &Context<'program>,
    checked: &dyn Fn(ItemId) -> Option<&'program Checked>,
) -> Diagnostics {
    let mut positions = UnorderedMap::default();
    for (position, item) in items.iter().enumerate() {
        positions.insert(*item, position);
    }
    let mut graph = Graph {
        items,
        positions,
        edges: Vec::new(),
    };
    for item in items {
        graph.add_type(*item, context);
        if let Some(checked) = checked(*item) {
            graph.add_code(*item, checked, context);
        }
    }
    // Places in code come first, because they are easier to understand in a message.
    for item in items {
        graph.add_implementation(*item, context);
    }
    graph.report(context)
}

/// A declaration, and a place in it.
#[derive(Clone, Copy)]
struct Place {
    item: ItemId,
    node: NodeId,
}

struct Graph<'program> {
    items: &'program [ItemId],
    positions: UnorderedMap<ItemId, usize>,
    edges: Vec<Edge>,
}

impl Graph<'_> {
    fn add_type(&mut self, item: ItemId, context: &Context<'_>) {
        let signature = (context.signatures)(item);
        let Some(signature) = signature else { return };
        if !matches!(signature.kind, SignatureKind::Type(..)) {
            return;
        }
        let mut types = Types::default();
        let arguments = checker::own_parameters(item, signature, context, &mut types);
        let source = Source::new(signature, &arguments);
        let mentioned: Vec<_> = Written::silent(*context, item, &mut types, |written| {
            declaration::types_in(&signature.kind)
                .into_iter()
                .map(|ty| (written.ty(ty, source), signature.types[ty].node))
                .collect()
        });
        for (ty, node) in mentioned {
            let mut seen = UnorderedSet::default();
            let place = Place { item, node };
            self.add_types_inside(place, ty, &types, &mut seen);
        }
    }

    fn add_types_inside(
        &mut self,
        place: Place,
        ty: TyId,
        types: &Types,
        seen: &mut UnorderedSet<TyId>,
    ) {
        if !seen.insert(ty) {
            return;
        }
        let content = types.get(ty);
        if let Ty::Named(other, arguments) = content {
            self.add_link(place, &Link::new(*other, arguments.clone()), types);
        }
        for part in content.parts() {
            self.add_types_inside(place, part, types, seen);
        }
    }

    fn add_code(&mut self, item: ItemId, checked: &Checked, context: &Context<'_>) {
        for used in &checked.uses {
            let node = used.node;
            for link in links::of_use(used, context) {
                self.add_link(Place { item, node }, &link, &checked.types);
            }
        }
    }

    /// An implementation uses its functions. A call of a function in the trait can lead to them.
    fn add_implementation(&mut self, item: ItemId, context: &Context<'_>) {
        let found = context.implementation(item);
        let contents = contents::contents(item, context);
        let (Some(found), Some(contents)) = (found, contents) else {
            return;
        };
        let node = found.implementation.node;
        let place = Place { item, node };
        let required = contents.required.iter().map(|required| &required.evidence);
        for link in links::of_evidence(required) {
            self.add_link(place, &link, &contents.types);
        }
        let mut types = contents.types;
        let parameters = (0..found.signature.generics.len()).map(ParamId::new);
        let parameters: Box<[_]> = parameters.map(|id| types.add(Ty::Param(id))).collect();
        for part in contents.functions {
            let links = match part.source {
                Contained::Own(own) => {
                    self.add_own_function(part.wanted, own, context);
                    vec![Link::new(own, parameters.clone())]
                }
                // Every use of a function that only the trait has leads to it already.
                Contained::Trait => Vec::new(),
                Contained::Inside(called) => links::of_called(&called),
            };
            for link in links {
                self.add_link(place, &link, &types);
            }
        }
    }

    /// The type parameters of the function in the trait stand for the same types as those of the
    /// function in the implementation.
    fn add_own_function(&mut self, wanted: ItemId, own: ItemId, context: &Context<'_>) {
        let inner = |item| {
            let signature = (context.signatures)(item)?;
            let outer = signature.enclosing?.generics;
            Some(outer..signature.generics.len())
        };
        let (Some(from), Some(to)) = (self.positions.get(&wanted), self.positions.get(&own)) else {
            return;
        };
        let pairs = inner(wanted).into_iter().flatten();
        for (parameter, other) in pairs.zip(inner(own).into_iter().flatten()) {
            self.edges.push(Edge {
                from: Point {
                    item: *from,
                    parameter,
                },
                to: Point {
                    item: *to,
                    parameter: other,
                },
                grows: false,
                place: context.name_of(own),
            });
        }
    }

    fn add_link(&mut self, place: Place, link: &Link, types: &Types) {
        let position = |item| self.positions.get(&item).copied();
        let (Some(index), Some(target)) = (position(place.item), position(link.item)) else {
            return;
        };
        for (position, argument) in link.arguments.iter().enumerate() {
            let mut found: BTreeMap<usize, Mention> = BTreeMap::new();
            let mut seen = UnorderedSet::default();
            parameters_in(*argument, types, &mut seen, &mut found);
            let whole = if let Ty::Row(row) = types.get(*argument) {
                // Effects do not grow if others are added, because there are only so many.
                &row.effects[..]
            } else {
                slice::from_ref(argument)
            };
            for ty in whole {
                if let Ty::Param(parameter) = types.get(*ty) {
                    found.insert(parameter.position(), Mention::Whole);
                }
            }
            for (parameter, mention) in found {
                self.edges.push(Edge {
                    from: Point {
                        item: index,
                        parameter,
                    },
                    to: Point {
                        item: target,
                        parameter: position,
                    },
                    grows: mention == Mention::Part,
                    place: Location::node(place.item, place.node),
                });
            }
        }
    }

    fn report(&self, context: &Context<'_>) -> Diagnostics {
        let mut next: BTreeMap<Point, BTreeSet<Point>> = BTreeMap::new();
        for edge in &self.edges {
            next.entry(edge.from).or_default().insert(edge.to);
        }
        let mut diagnostics = Diagnostics::default();
        let mut reported: Vec<Point> = Vec::new();
        let growing = self.edges.iter().filter(|edge| edge.grows);
        for edge in growing {
            let is_cycle = leads_to(edge.to, edge.from, &next);
            let is_same = |other: &Point| {
                leads_to(edge.from, *other, &next) && leads_to(*other, edge.from, &next)
            };
            if !is_cycle || reported.iter().any(is_same) {
                continue;
            }
            reported.push(edge.from);
            let name = |index: usize| {
                let item = self.items.get(index);
                item.map_or(String::new(), |item| context.text(item.name))
            };
            let from = name(edge.from.item);
            let to = if edge.from.item == edge.to.item {
                "itself".to_owned()
            } else {
                format!("`{}`", name(edge.to.item))
            };
            let message = format!(
                "`{from}` uses {to} with a larger type each time, which would never end; use the \
                 same type each time"
            );
            diagnostics.error(Report::new(SpecRule::TYP_32, edge.place, message));
        }
        diagnostics
    }
}

/// Finds the positions of the type parameters inside of a type.
fn parameters_in(
    ty: TyId,
    types: &Types,
    seen: &mut UnorderedSet<TyId>,
    found: &mut BTreeMap<usize, Mention>,
) {
    if !seen.insert(ty) {
        return;
    }
    let content = types.get(ty);
    if let Ty::Param(parameter) = content {
        found.insert(parameter.position(), Mention::Part);
    }
    for part in content.parts() {
        parameters_in(part, types, seen, found);
    }
}

fn leads_to(from: Point, to: Point, next: &BTreeMap<Point, BTreeSet<Point>>) -> bool {
    let mut seen = BTreeSet::from([from]);
    let mut waiting = vec![from];
    while let Some(point) = waiting.pop() {
        if point == to {
            return true;
        }
        let reachable = next.get(&point).into_iter().flatten();
        for following in reachable {
            if seen.insert(*following) {
                waiting.push(*following);
            }
        }
    }
    false
}
