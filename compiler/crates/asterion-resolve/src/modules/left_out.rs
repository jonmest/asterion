//! Finds a trait in the modules of the standard library that a program does not reach (MOD-31).

use asterion_span::{FileId, Symbol};

use crate::modules::elsewhere;
use crate::modules::item_tree::ItemKind;
use crate::modules::names::Program;

/// What stands before the dot of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalledOn {
    /// A value, as in `shape.area()`.
    Value,
    /// A type, as in `Shape.unit()`.
    Type,
}

/// A trait with a function `name`, in a module that the program does not reach yet.
pub struct TraitElsewhere {
    /// The path of the module.
    pub module: String,
    /// The name of the trait.
    pub name: String,
}

/// Finds a trait whose function `name` the file `from` could call after an import of a module that
/// the program does not reach yet. On a value, only a function with `self` counts.
#[must_use]
pub fn trait_elsewhere(
    program: Program<'_>,
    from: FileId,
    name: Symbol,
    called: CalledOn,
) -> Option<TraitElsewhere> {
    let name = program.text(name);
    let mut modules = elsewhere::usable_modules(program, from);
    modules.retain(|(_, file)| program.modules.is_left_out(*file));
    modules.retain(|(_, file)| (program.mentions)(*file, &name));
    modules.into_iter().find_map(|(module, file)| {
        let mut items = (program.trees)(file).items.iter();
        items.find_map(|item| {
            let ItemKind::TraitFunction { takes_self } = item.kind else {
                return None;
            };
            let whole = program.text(item.id.name);
            let (owner, function) = whole.split_once('.')?;
            let fits = function == name && (takes_self || called == CalledOn::Type);
            (fits && item.visible_to(from, program.modules)).then(|| TraitElsewhere {
                module: module.clone(),
                name: owner.to_owned(),
            })
        })
    })
}
