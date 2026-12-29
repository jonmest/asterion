//! What only one target has.

use crate::generated::ONLY_ON;

/// A part of the standard library that only one target has (PKG-03). The table is in the
/// specification, and everything else works on every target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnlyOn {
    /// The module, such as `std/net/http`.
    pub module: &'static str,
    /// The effect of the module that this is about. Without one, it is about the whole module.
    pub effect: Option<&'static str>,
    /// The target that has it, `native` or `browser`, or `everywhere` for a part of a folder that only
    /// one target has.
    pub target: &'static str,
}

impl OnlyOn {
    /// All rows of the table, in its order.
    pub const ALL: &[Self] = ONLY_ON;

    /// The only target that has the module of the library: that of its row, or of the nearest module
    /// above it with one. `None` for a module that every target has.
    #[must_use]
    pub fn target_of(module: &str) -> Option<&'static str> {
        nearest(Self::ALL, module)
    }
}

/// `OnlyOn::target_of` with these rows.
fn nearest(rows: &[OnlyOn], module: &str) -> Option<&'static str> {
    let above = |row: &&OnlyOn| {
        let rest = module.strip_prefix(row.module);
        row.effect.is_none() && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let row = rows
        .iter()
        .filter(above)
        .max_by_key(|row| row.module.len())?;
    (row.target != EVERYWHERE).then_some(row.target)
}

/// What a row says of a part that every target has.
const EVERYWHERE: &str = "everywhere";

#[cfg(test)]
mod tests {
    use super::{OnlyOn, nearest};

    // [PKG-03]
    #[test]
    fn a_module_is_where_the_nearest_one_above_it_is() {
        let row = |module, effect, target| OnlyOn {
            module,
            effect,
            target,
        };
        let rows = [
            row("std/a", None, "native"),
            row("std/a/plain", None, "everywhere"),
            row("std/a/plain/page", None, "browser"),
            row("std/b", Some("Net"), "native"),
        ];
        let targets = [
            ("std/a", Some("native")),
            ("std/a/part/inner", Some("native")),
            ("std/ab", None),
            ("std/a/plain", None),
            ("std/a/plain/part", None),
            ("std/a/plain/page/part", Some("browser")),
            ("std/b", None),
            ("std/b/part", None),
        ];
        for (module, target) in targets {
            assert_eq!(nearest(&rows, module), target, "{module}");
        }
    }
}
