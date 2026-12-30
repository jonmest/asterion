use std::rc::Rc;

struct Node {
    left: Tree,
    value: i64,
    right: Tree,
}

type Tree = Option<Rc<Node>>;

fn tree(depth: i64) -> Tree {
    if depth == 0 {
        return None;
    }
    let part = tree(depth - 1);
    Some(Rc::new(Node {
        left: part.clone(),
        value: depth,
        right: part,
    }))
}

/// Rust has no generators yet, so what is left to visit is kept by hand.
struct Values<'tree> {
    waiting: Vec<&'tree Node>,
}

impl<'tree> Values<'tree> {
    fn new(tree: &'tree Tree) -> Self {
        let mut values = Self {
            waiting: Vec::new(),
        };
        values.go_left(tree);
        values
    }

    fn go_left(&mut self, mut tree: &'tree Tree) {
        while let Some(node) = tree {
            self.waiting.push(node);
            tree = &node.left;
        }
    }
}

impl Iterator for Values<'_> {
    type Item = i64;

    fn next(&mut self) -> Option<i64> {
        let node = self.waiting.pop()?;
        self.go_left(&node.right);
        Some(node.value)
    }
}

fn sum_until(tree: &Tree, limit: i64) -> i64 {
    let mut sum = 0;
    for number in Values::new(tree) {
        sum += number;
        if sum >= limit {
            break;
        }
    }
    sum
}

fn main() {
    let depth = rounds::size() as i64;
    let tree = tree(depth);
    let limit = 3 * (1 << (depth - 1));
    rounds::run(|| sum_until(&tree, limit).to_string());
}
