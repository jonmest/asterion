//! The implementations that stand after `deriving`, as declarations of the file.

use asterion_span::ItemId;
use asterion_syntax::ast::{self, AstNode, Item};

use crate::derive::form;
use crate::derive::signature::{self, Derivable, DerivedFunction};
use crate::source_map::{self, Declaration, Derivation, Ids, Member, Parent};

/// The implementations after `deriving`, each with its functions if it has some.
pub(crate) fn derived(item: &Item, ty: ItemId, ids: &mut Ids<'_>) -> Vec<Declaration> {
    let Item::TypeDecl(declared) = item else {
        return Vec::new();
    };
    let target = source_map::identity(item) + &form::names_of(declared.generics().as_ref());
    let mut found = Vec::new();
    let mut is_shaped = false;
    let lists = declared.deriving().into_iter();
    let traits = lists.flat_map(|list| list.traits());
    for syntax in traits {
        let Some(name) = syntax.name() else { continue };
        let name = source_map::without_spaces(name.syntax());
        for part in signature::parts(&name) {
            let name = match part {
                Some(part) => part.name(),
                None => name.as_str(),
            };
            let of = match source(name, &syntax, declared) {
                Source::Written(of) => Some(of),
                Source::PassedOn => None,
                Source::Nobody => continue,
            };
            let derivation = Derivation {
                syntax: syntax.clone(),
                of,
                part: *part,
                ty,
                implementation: None,
                function: DerivedFunction::Main,
            };
            let needs_shape = Derivable::named(name).is_some_and(Derivable::is_shaped);
            let name = format!("impl {name} for {target}");
            found.extend(implementation(item, &derivation, &name, ids));
            // The first trait that needs the shape of the type brings it (TYP-39).
            if needs_shape && !is_shaped {
                is_shaped = true;
                let shaped = Derivation {
                    of: Some(Derivable::Shaped),
                    function: DerivedFunction::Shape,
                    ..derivation
                };
                let name = format!("impl {} for {target}", Derivable::Shaped.name());
                found.extend(implementation(item, &shaped, &name, ids));
            }
        }
    }
    found
}

/// Who provides the functions of a trait after `deriving`.
enum Source {
    /// The compiler writes the function.
    Written(Derivable),
    /// The type inside has them, and the `opaque` type passes them on (MOD-17).
    PassedOn,
    /// Nobody: the checker reports that the trait cannot be derived.
    Nobody,
}

/// Who provides the functions of the trait `name` after `deriving`.
fn source(name: &str, syntax: &ast::DerivedTrait, declared: &ast::TypeDecl) -> Source {
    let is_wrapper = form::is_wrapper(declared);
    // `Decode(parse)` is written also for a type that wraps another (MOD-21). `Codec(parse)` gives
    // the function to `Decode`.
    let stated = syntax
        .name()
        .map(|stated| source_map::without_spaces(stated.syntax()));
    let is_half = stated.is_some_and(|stated| stated != name);
    let has_function = syntax.function().is_some() && !is_half;
    let of = Derivable::named(name).filter(|of| match of {
        // Without a function, an `opaque` type gets a message that asks for one.
        Derivable::Decode | Derivable::FromAttribute | Derivable::FromColumn => true,
        // Nor can it be read without a check, so it gets a message that says so. As a row, it is read
        // with its `FromColumn`, which checks it.
        Derivable::Arguments | Derivable::Arbitrary | Derivable::FromRow => !has_function,
        Derivable::Eq
        | Derivable::Ord
        | Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::Shaped
        | Derivable::ToRow
        | Derivable::ToSql
        | Derivable::ToAttribute => !is_wrapper && !has_function,
    });
    match of {
        Some(of) => Source::Written(of),
        None if is_wrapper && !has_function => Source::PassedOn,
        None => Source::Nobody,
    }
}

/// The declarations that stand for one derived implementation.
fn implementation(
    item: &Item,
    derivation: &Derivation,
    name: &str,
    ids: &mut Ids<'_>,
) -> Vec<Declaration> {
    let implementation = ids.next(name);
    let written = derivation.of.map_or(&[][..], Derivable::functions);
    let functions = written.iter().filter_map(|function| {
        let text = function.name(derivation.of?);
        let member = Member {
            name: ids.symbols.intern(text),
            item: ids.next(&format!("{name}.{text}")),
            has_body: true,
        };
        Some((*function, member))
    });
    let functions: Vec<_> = functions.collect();
    let mut found = vec![Declaration {
        id: implementation,
        syntax: item.clone(),
        parent: Parent::Derived(derivation.clone()),
        members: functions.iter().map(|(_, member)| *member).collect(),
        origin: None,
    }];
    for (function, member) in functions {
        found.push(Declaration {
            id: member.item,
            syntax: item.clone(),
            parent: Parent::Derived(Derivation {
                implementation: Some(implementation),
                function,
                ..derivation.clone()
            }),
            members: Vec::new(),
            origin: None,
        });
    }
    found
}
