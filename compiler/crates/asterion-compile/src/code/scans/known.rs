//! Finds the declarations of the standard library that targets know (EXP-19).

use asterion_check::Context;
use asterion_core::{Collection, Implementation, Known, OrderOf, Ty, Walk};
use asterion_span::ItemId;
use asterion_spec::library::{self, names};

/// The declarations of the library, with `implementations`, which are those of the library and of the
/// program.
pub(crate) fn find<'program>(
    implementations: impl Iterator<Item = &'program Implementation> + Clone,
    context: &Context<'_>,
) -> Known {
    Known {
        fail: context.item_in_prelude("Fail"),
        option: context.item_in_prelude("Option"),
        result: context.item_in_prelude("Result"),
        ord: context.item_in_prelude("Ord"),
        map: context.item_of(names::MAP),
        set: context.item_of(names::SET),
        orders: orders(implementations.clone(), context),
        iter: context.item_in_prelude("Iter"),
        calculating: calculating(context),
        literals: literals(context),
        walks: walks(implementations, context),
        range_without_end: context.item_of(names::RANGE_WITHOUT_END),
        range_with_end: context.item_of(names::RANGE_WITH_END),
        enumerate: context.item_of(names::ENUMERATE),
        zip: context.item_of(names::ZIP),
    }
}

/// The functions `compare` of `Ord` for the types that a comparison in Core has.
fn orders<'program>(
    all: impl Iterator<Item = &'program Implementation>,
    context: &Context<'_>,
) -> Vec<OrderOf> {
    let ord = context.item_in_prelude("Ord");
    let own = all.filter(|own| Some(own.of) == ord && own.type_parameters.is_empty());
    let orders = own.filter_map(|own| {
        let mut members = own.functions.iter();
        let compare = members.find(|member| member.name == "compare")?;
        Some(OrderOf {
            ty: own.target.clone(),
            compare: compare.used.function,
        })
    });
    orders.collect()
}

/// The traits of the prelude whose functions compare and calculate with numbers.
fn calculating(context: &Context<'_>) -> Vec<ItemId> {
    let traits = library::CALCULATING.iter();
    let traits = traits.filter_map(|name| context.item_in_prelude(name));
    traits.collect()
}

/// The functions of traits that a number in generic code calls (TYP-85).
fn literals(context: &Context<'_>) -> Vec<ItemId> {
    let functions = library::LITERALS.iter();
    let functions = functions.filter_map(|it| context.function_in_prelude(it.of, it.name));
    functions.collect()
}

/// The implementations of `Iter` for the collections of the library.
fn walks<'program>(
    implementations: impl Iterator<Item = &'program Implementation>,
    context: &Context<'_>,
) -> Vec<Walk> {
    let Some(iter) = context.item_in_prelude("Iter") else {
        return Vec::new();
    };
    let collections = [
        (Collection::Range, context.item_in_prelude("Range")),
        (Collection::List, context.item_of(names::LIST)),
        (Collection::Queue, context.item_of(names::QUEUE)),
        (Collection::Map, context.item_of(names::MAP)),
        (Collection::Set, context.item_of(names::SET)),
        (Collection::SortedMap, context.item_of(names::SORTED_MAP)),
        (Collection::SortedSet, context.item_of(names::SORTED_SET)),
    ];
    let collection = |target: &Ty| {
        if let Ty::Array(_) = target {
            return Some(Collection::Array);
        }
        let Ty::Named { id, .. } = target else {
            return None;
        };
        let mut collections = collections.into_iter();
        let found = collections.find(|(_, item)| *item == Some(*id))?;
        Some(found.0)
    };
    let all = implementations.filter(|own| own.of == iter);
    let walks = all.filter_map(|own| {
        let function = |name: &str| -> Option<ItemId> {
            let mut members = own.functions.iter();
            let found = members.find(|member| member.name == name)?;
            Some(found.used.function)
        };
        Some(Walk {
            through: collection(&own.target)?,
            start: function("start")?,
            next: function("next")?,
        })
    });
    walks.collect()
}
