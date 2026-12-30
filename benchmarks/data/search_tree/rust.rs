use std::cmp::Ordering;

type Tree = Option<Box<Node>>;

struct Node {
    left: Tree,
    key: i64,
    right: Tree,
    height: i32,
}

fn height(tree: &Tree) -> i32 {
    tree.as_ref().map_or(0, |node| node.height)
}

impl Node {
    fn measure(&mut self) {
        self.height = height(&self.left).max(height(&self.right)) + 1;
    }
}

fn turned_right(mut node: Box<Node>) -> Box<Node> {
    let Some(mut left) = node.left.take() else {
        return node;
    };
    node.left = left.right.take();
    node.measure();
    left.right = Some(node);
    left.measure();
    left
}

fn turned_left(mut node: Box<Node>) -> Box<Node> {
    let Some(mut right) = node.right.take() else {
        return node;
    };
    node.right = right.left.take();
    node.measure();
    right.left = Some(node);
    right.measure();
    right
}

/// The node, turned if one side is higher than the other by two.
fn balanced(mut node: Box<Node>) -> Box<Node> {
    if height(&node.left) > height(&node.right) + 1 {
        let is_inner = |left: &Box<Node>| height(&left.right) > height(&left.left);
        if node.left.as_ref().is_some_and(is_inner) {
            node.left = node.left.map(turned_left);
        }
        return turned_right(node);
    }
    if height(&node.right) > height(&node.left) + 1 {
        let is_inner = |right: &Box<Node>| height(&right.left) > height(&right.right);
        if node.right.as_ref().is_some_and(is_inner) {
            node.right = node.right.map(turned_right);
        }
        return turned_left(node);
    }
    node.measure();
    node
}

fn insert(tree: Tree, new: i64) -> Tree {
    let Some(mut node) = tree else {
        return Some(Box::new(Node {
            left: None,
            key: new,
            right: None,
            height: 1,
        }));
    };
    match new.cmp(&node.key) {
        Ordering::Less => node.left = insert(node.left, new),
        Ordering::Greater => node.right = insert(node.right, new),
        Ordering::Equal => return Some(node),
    }
    Some(balanced(node))
}

fn contains(tree: &Tree, wanted: i64) -> bool {
    let Some(node) = tree else { return false };
    match wanted.cmp(&node.key) {
        Ordering::Less => contains(&node.left, wanted),
        Ordering::Greater => contains(&node.right, wanted),
        Ordering::Equal => true,
    }
}

fn main() {
    let numbers = rounds::numbers(rounds::size(), 1_000_000);
    rounds::run(|| {
        let tree = numbers
            .iter()
            .fold(None, |tree, number| insert(tree, *number));
        let found = numbers.iter().filter(|number| contains(&tree, *number + 1));
        let found = found.count();
        format!("{}/{found}", height(&tree))
    });
}
