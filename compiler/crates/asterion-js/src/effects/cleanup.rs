//! `defer`.
//!
//! A block with deferred code keeps a list of functions, and adds one when it reaches a `defer`.
//! The runtime calls them in `finally`, so it does not matter how the block ends.

use asterion_core::{Body, Expr, ExprId, Step};
use asterion_span::UnorderedMap;

use crate::code::loops::Around;
use crate::code::statements;
use crate::code::statements::{Code, Target};
use crate::effects::waiting::Branch;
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
        let (space, inside) = (statements::indent(depth), statements::indent(depth + 1));
        // Calling the same function again is not the last thing that happens (EXP-38).
        let target = match target {
            Target::Result => Target::Block,
            Target::Block
            | Target::Clause
            | Target::Variable(_)
            | Target::Named(_)
            | Target::Ignored => target,
        };
        let branch = self.branch();
        let has_waiting = steps.iter().any(|step| {
            matches!(self.body.expressions[step.value], Expr::Defer(value) if self.yields.contains(value, branch))
        });
        let write = || {
            let mut text = String::new();
            for step in steps {
                if let Expr::Defer(value) = self.body.expressions[step.value] {
                    let run = self.deferred_action(value, branch, depth + 1);
                    let statement = format!("{inside}{list}.push({run});\n");
                    text.push_str(&statement);
                } else {
                    text.push_str(&self.step(*step, depth + 1));
                }
            }
            text + &self.statements(value, target, depth + 1)
        };
        let code = self.inside(Around::Cleanup, write).code;
        let text = format!("{space}const {list} = [];\n{space}try {{\n{code}");
        let clean = if has_waiting {
            format!("yield* $.cleanUpWaiting({list});")
        } else {
            format!("$.cleanUp({list});")
        };
        let end = format!(
            "{space}}} catch (error) {{\n{inside}$.rethrow(error);\n{space}}} finally {{\n{inside}{clean}\n{space}}}\n"
        );
        text + &end
    }

    fn deferred_action(&self, value: ExprId, branch: Branch, depth: usize) -> String {
        if self.yields.contains(value, branch) {
            format!(
                "$.waiting({})",
                self.generator(Around::Inner, "", value, depth)
            )
        } else {
            self.arrow("", value, depth)
        }
    }
}
