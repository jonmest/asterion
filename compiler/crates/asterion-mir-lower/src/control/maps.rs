//! A `for` over a `Map` or a `Set`, as a walk through the balanced tree in key order (EXP-19).
//!
//! The tree is walked without building an array of its entries and without a pair or an `Option`
//! for each entry. The nodes whose left subtree is still to be walked are kept on a stack of
//! linked objects that only the loop sees.

use asterion_core::{Integer, Pattern, PatternId, Ty, Walked};
use asterion_mir::{Block, Class, LabelId, LocalId, Statement};
use asterion_mir::{Compared, Comparison, Value};

use crate::code::function::{Lowering, Valued};
use crate::control::loops::ForLoop;
use crate::effects::Exit;
use crate::problem::{Lowered, Problem};

/// The tag of a link of the stack inside the loop.
const STACK_LINK: u16 = 0xffff;
/// The tag of the empty stack.
const STACK_EMPTY: u16 = 0xfffe;

/// What the tree of a map or a set looks like.
struct TreeInfo {
    tree: Ty,
    node_tag: u16,
    empty_tag: u16,
    key: u32,
    key_ty: Ty,
    value: u32,
    value_ty: Ty,
    left: u32,
    right: u32,
}

/// The locals and labels of one tree walk.
struct Walk {
    info: TreeInfo,
    current: LocalId,
    stack: LocalId,
    outer: LabelId,
    inner: LabelId,
}

impl Lowering<'_, '_> {
    /// The loop of a `for` over a map or a set.
    pub(super) fn tree_loop(&mut self, found: &ForLoop, kind: Walked) -> Lowered<Valued> {
        let items = self.expression(found.items)?;
        let (info, tree) = self.tree_info(&items)?;
        let current = self.local("current", Class::Object)?;
        self.emit(Statement::Let(current, Value::Copy(tree)));
        let stack = self.local("stack", Class::Object)?;
        let empty = self.context.empty_variant(STACK_EMPTY)?;
        self.emit(Statement::Let(stack, Value::Static(empty)));
        let walk = Walk {
            info,
            current,
            stack,
            outer: self.loop_label(found.id),
            inner: self.label(),
        };
        self.exits.push(Exit::Loop(walk.outer));
        let block = self.block(|this| this.walk_round(found, &walk, kind));
        self.exits.pop();
        let (block, ()) = block?;
        self.emit(Statement::Loop(walk.outer, block));
        self.unit()
    }

    /// The shape of the tree field of a map or a set.
    fn tree_info(&mut self, items: &Valued) -> Lowered<(TreeInfo, LocalId)> {
        let layout = self.context.fields_of(&items.ty, None)?;
        let (tree_pos, tree_ty) = layout.field("tree")?;
        let tree = self
            .assign("tree", tree_ty.clone(), Value::Field(items.local, tree_pos))?
            .local;
        let node = self.context.fields_of(&tree_ty, Some("Node"))?;
        let empty = self.context.fields_of(&tree_ty, Some("Empty"))?;
        let (key, key_ty) = node.field("_0")?;
        let (value, value_ty) = node.field("_1")?;
        let (left, _) = node.field("_2")?;
        let (right, _) = node.field("_3")?;
        Ok((
            TreeInfo {
                tree: tree_ty,
                node_tag: node.tag,
                empty_tag: empty.tag,
                key,
                key_ty,
                value,
                value_ty,
                left,
                right,
            },
            tree,
        ))
    }

    /// One round: find the next node, move the tree to its right subtree, and run the body.
    fn walk_round(&mut self, found: &ForLoop, walk: &Walk, kind: Walked) -> Lowered<()> {
        self.descend(walk)?;
        let node = self.take_node(walk)?;
        self.yield_node(found, walk, kind, node)
    }

    /// Goes down the left subtrees, pushing each node that has one.
    fn descend(&mut self, walk: &Walk) -> Lowered<()> {
        let inner = walk.inner;
        let block = self.block(|this| {
            let is_node = this.tag_is(walk.current, walk.info.node_tag)?;
            this.leave_unless(is_node, inner);
            let left = this.assign(
                "left",
                walk.info.tree.clone(),
                Value::Field(walk.current, walk.info.left),
            )?;
            let is_empty = this.tag_is(left.local, walk.info.empty_tag)?;
            let (push, ()) = this.block(|this| {
                let link = this.local("link", Class::Object)?;
                let fields = vec![walk.current, walk.stack];
                let value = Value::New {
                    tag: STACK_LINK,
                    fields,
                };
                this.emit(Statement::Let(link, value));
                this.emit(Statement::Set(walk.stack, link));
                this.emit(Statement::Set(walk.current, left.local));
                Ok(())
            })?;
            let (stay, ()) = this.block(|this| {
                this.emit(Statement::Break(inner));
                Ok(())
            })?;
            this.emit(Statement::If {
                condition: is_empty,
                then: stay,
                otherwise: push,
            });
            Ok(())
        })?;
        self.emit(Statement::Loop(inner, block.0));
        Ok(())
    }

    /// Takes the node that the walk reached from the current tree or from the stack.
    fn take_node(&mut self, walk: &Walk) -> Lowered<LocalId> {
        let node = self.local("node", Class::Object)?;
        self.emit(Statement::Declare(node));
        let is_node = self.tag_is(walk.current, walk.info.node_tag)?;
        let (from_current, ()) = self.block(|this| {
            this.emit(Statement::Set(node, walk.current));
            Ok(())
        })?;
        let (from_stack, ()) = self.block(|this| {
            let is_empty = this.tag_is(walk.stack, STACK_EMPTY)?;
            let has_node = this.assign("has_node", Ty::Bool, Value::Not(is_empty))?;
            let (pop, ()) = this.block(|this| this.pop_stack(walk, node))?;
            let empty = Block(vec![Statement::Break(walk.outer)]);
            this.emit(Statement::If {
                condition: has_node.local,
                then: pop,
                otherwise: empty,
            });
            Ok(())
        })?;
        self.emit(Statement::If {
            condition: is_node,
            then: from_current,
            otherwise: from_stack,
        });
        Ok(node)
    }

    /// Pops a node from the stack into `node`.
    fn pop_stack(&mut self, walk: &Walk, node: LocalId) -> Lowered<()> {
        let top = self.assign("top", walk.info.tree.clone(), Value::Field(walk.stack, 0))?;
        let rest = self.local("rest", Class::Object)?;
        self.emit(Statement::Let(rest, Value::Field(walk.stack, 1)));
        self.emit(Statement::Set(walk.stack, rest));
        self.emit(Statement::Set(node, top.local));
        Ok(())
    }

    /// Yields the fields of a node to the pattern of the loop and runs the body.
    fn yield_node(
        &mut self,
        found: &ForLoop,
        walk: &Walk,
        kind: Walked,
        node: LocalId,
    ) -> Lowered<()> {
        let key = self.assign(
            "key",
            walk.info.key_ty.clone(),
            Value::Field(node, walk.info.key),
        )?;
        let right = self.assign(
            "right",
            walk.info.tree.clone(),
            Value::Field(node, walk.info.right),
        )?;
        match kind {
            Walked::Map => {
                let value = self.assign(
                    "value",
                    walk.info.value_ty.clone(),
                    Value::Field(node, walk.info.value),
                )?;
                self.emit(Statement::Set(walk.current, right.local));
                self.bind_pair(found.item, &key, &value)?;
            }
            Walked::Set => {
                self.emit(Statement::Set(walk.current, right.local));
                self.bind_pattern(found.item, &key)?;
            }
            Walked::Range(_) | Walked::Array | Walked::List => {
                return Err(Problem::Broken(
                    "a tree loop that is not over a map or a set",
                ));
            }
        }
        self.expression(found.round)?;
        Ok(())
    }

    /// Gives a pair pattern its two parts without making a pair, or makes the pair for any other
    /// pattern.
    fn bind_pair(&mut self, pattern: PatternId, first: &Valued, second: &Valued) -> Lowered<()> {
        match &self.body.patterns[pattern] {
            Pattern::Any => Ok(()),
            Pattern::Tuple(parts) => {
                let [left, right] = &parts[..] else {
                    return Err(Problem::Broken("a tuple pattern with another length"));
                };
                self.bind_pattern(*left, first)?;
                self.bind_pattern(*right, second)
            }
            Pattern::Variable(..)
            | Pattern::Literal(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_)
            | Pattern::Or(_) => {
                let ty = Ty::Tuple(vec![first.ty.clone(), second.ty.clone()].into());
                let fields = vec![first.local, second.local];
                let pair = self.assign("pair", ty, Value::New { tag: 0, fields })?;
                self.bind_pattern(pattern, &pair)
            }
        }
    }

    /// Whether the tag of an object is `tag`.
    fn tag_is(&mut self, object: LocalId, tag: u16) -> Lowered<LocalId> {
        let kind = Ty::Integer(Integer::U16);
        let found = self.assign("tag", kind.clone(), Value::Tag(object))?;
        let expected = self.number(kind, u64::from(tag))?;
        let comparison = Value::Compare {
            operator: Comparison::Equal,
            compared: Compared::Word,
            left: found.local,
            right: expected.local,
        };
        Ok(self.assign("is_tag", Ty::Bool, comparison)?.local)
    }
}
