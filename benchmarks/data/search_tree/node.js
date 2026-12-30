import { numbers, run, size } from "../../shared/rounds.js";

const height = (node) => (node === null ? 0 : node.height);

function measure(node) {
  node.height = Math.max(height(node.left), height(node.right)) + 1;
}

function turnedRight(node) {
  const left = node.left;
  node.left = left.right;
  measure(node);
  left.right = node;
  measure(left);
  return left;
}

function turnedLeft(node) {
  const right = node.right;
  node.right = right.left;
  measure(node);
  right.left = node;
  measure(right);
  return right;
}

// The node, turned if one side is higher than the other by two.
function balanced(node) {
  if (height(node.left) > height(node.right) + 1) {
    if (height(node.left.right) > height(node.left.left)) node.left = turnedLeft(node.left);
    return turnedRight(node);
  }
  if (height(node.right) > height(node.left) + 1) {
    if (height(node.right.left) > height(node.right.right)) node.right = turnedRight(node.right);
    return turnedLeft(node);
  }
  measure(node);
  return node;
}

function insert(node, key) {
  if (node === null) return { left: null, right: null, key, height: 1 };
  if (key === node.key) return node;
  if (key < node.key) node.left = insert(node.left, key);
  else node.right = insert(node.right, key);
  return balanced(node);
}

function contains(node, key) {
  while (node !== null && node.key !== key) node = key < node.key ? node.left : node.right;
  return node !== null;
}

const input = numbers(size, 1000000);
run(() => {
  const tree = input.reduce(insertInto, null);
  const found = input.filter((number) => contains(tree, number + 1)).length;
  return `${height(tree)}/${found}`;
});

function insertInto(tree, key) {
  return insert(tree, key);
}
