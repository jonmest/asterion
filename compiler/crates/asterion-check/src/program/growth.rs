//! Finds declarations that refer to themselves with ever-growing type arguments (TYP-32).
//!
//! Every type parameter is a point in a graph. There is an edge from a parameter `T` of `f` to a
//! parameter `U` of `g` if `f` uses `g` and the argument for `U` mentions `T`. If `T` is only a
//! part of that argument, as in `List[T]`, the edge grows. Types grow without end exactly if there
//! is a cycle with an edge that grows. Such a cycle never leaves a module, because modules do not
//! import each other in cycles (MOD-05).

use std::collections::{BTreeMap, BTreeSet};
use std::slice;

use asterion_diag::{Diagnostics, Location, Report};
use asterion_resolve::SignatureKind;
use asterion_span::{Anchor, FileId, ItemId, NodeId, UnorderedSet};
use asterion_spec::SpecRule;

use crate::checked::{Checked, Use};
use crate::context::Context;
use crate::types::ty::{Ty, TyId, Types};
use crate::types::written::{Source, Written};
use crate::{checker, declaration};

/// A type parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Point {
    /// The position of its declaration in the module.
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

/// Reports declarations in a module that refer to themselves with ever-growing type arguments.
pub fn endless_types<'program>(
    file: FileId,
    context: &Context<'program>,
    checked: &dyn Fn(ItemId) -> Option<&'program Checked>,
) -> Diagnostics {
    let items = &(context.program().trees)(file).items;
    let items: Vec<ItemId> = items.iter().map(|item| item.id).collect();
    let mut graph = Graph {
        items: &items,
        edges: Vec::new(),
    };
    for item in &items {
        graph.add_type(*item, context);
        if let Some(checked) = checked(*item) {
            for used in &checked.uses {
                graph.add_use(*item, used, &checked.types);
            }
        }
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
        let mut hidden = Diagnostics::default();
        let arguments = checker::own_parameters(signature, &mut types);
        let source = Source {
            written: &signature.types,
            arguments: &arguments,
        };
        let mut written = Written::new(*context, item, &mut types, &mut hidden);
        let mentioned = declaration::types_in(&signature.kind).into_iter();
        let mentioned: Vec<_> = mentioned
            .map(|ty| (written.ty(ty, source), signature.types[ty].node))
            .collect();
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
            let used = Use {
                item: *other,
                arguments: arguments.clone(),
                node: place.node,
            };
            self.add_use(place.item, &used, types);
        }
        for part in content.parts() {
            self.add_types_inside(place, part, types, seen);
        }
    }

    fn add_use(&mut self, item: ItemId, used: &Use, types: &Types) {
        let position = |item| self.items.iter().position(|other| *other == item);
        let (Some(index), Some(target)) = (position(item), position(used.item)) else {
            return;
        };
        let node = used.node;
        for (position, argument) in used.arguments.iter().enumerate() {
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
                    place: Location::Node(Anchor { item, node }),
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
        let mut reported = BTreeSet::new();
        let growing = self.edges.iter().filter(|edge| edge.grows);
        for edge in growing {
            let is_cycle = leads_to(edge.to, edge.from, &next);
            if !is_cycle || !reported.insert(edge.from.item) {
                continue;
            }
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
                "`{from}` needs {to} with a larger type each time, so it would need endlessly \
                 many types"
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
