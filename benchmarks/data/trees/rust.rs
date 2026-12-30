enum Tree {
    Leaf,
    Node { left: Box<Tree>, right: Box<Tree> },
}

fn tree(depth: usize) -> Tree {
    if depth == 0 {
        return Tree::Leaf;
    }
    Tree::Node {
        left: Box::new(tree(depth - 1)),
        right: Box::new(tree(depth - 1)),
    }
}

fn leaves(tree: &Tree) -> i64 {
    match tree {
        Tree::Leaf => 1,
        Tree::Node { left, right } => leaves(left) + leaves(right),
    }
}

fn main() {
    let depth = rounds::size();
    let kept = tree(depth);
    rounds::run(|| {
        let sum: i64 = (0..8).map(|less| leaves(&tree(depth - less % 3))).sum();
        (sum + leaves(&kept)).to_string()
    });
}
