//! `defer`.
//!
//! A block with deferred code keeps a list of functions, and adds one when it reaches a `defer`.
//! The runtime calls them in `finally`, so it does not matter how the block ends.

use asterion_core::{Body, Expr, ExprId, Step};
use asterion_span::UnorderedMap;

use crate::code;
use crate::code::{Code, Target};
use crate::names::Names;

/// Gives a name to the list of each block that needs one.
pub(crate) fn name_lists(body: &Body, names: &mut Names) -> UnorderedMap<ExprId, String> {
    let mut lists = UnorderedMap::default();
    let is_defer = |step: &Step| matches!(body.expressions[step.value], Expr::Defer(_));
    for (id, expr) in body.expressions.iter() {
        if let Expr::Block { steps, .. } = expr
            && steps.iter().any(is_defer)
        {
            lists.insert(id, names.unique("deferred"));
        }
    }
    lists
}

/// The parts of a block with deferred code.
pub(crate) struct Deferring<'code> {
    /// The name of its list.
    pub(crate) list: &'code str,
    pub(crate) steps: &'code [Step],
    pub(crate) value: ExprId,
}

impl Code<'_> {
    // [EXP-33], [EXP-34]
    pub(crate) fn block_with_cleanup(
        &self,
        Deferring { list, steps, value }: Deferring<'_>,
        target: Target,
        depth: usize,
    ) -> String {
        let (space, inside) = (code::indent(depth), code::indent(depth + 1));
        let mut text = format!("{space}const {list} = [];\n{space}try {{\n");
        for step in steps {
            if let Expr::Defer(value) = self.body.expressions[step.value] {
                let run = self.arrow("", value, depth + 1);
                let statement = format!("{inside}{list}.push({run});\n");
                text.push_str(&statement);
            } else {
                text.push_str(&self.step(*step, depth + 1));
            }
        }
        // Calling the same function again is not the last thing that happens (EXP-38).
        let target = match target {
            Target::Result => Target::Block,
            Target::Block | Target::Clause | Target::Ignored => target,
        };
        text.push_str(&self.statements(value, target, depth + 1));
        let end = format!("{space}}} finally {{\n{inside}$.cleanUp({list});\n{space}}}\n");
        text + &end
    }
}
