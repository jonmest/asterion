import { run, size } from "../../shared/rounds.js";

function made(depth) {
  if (depth === 0) return null;
  const part = made(depth - 1);
  return { left: part, value: depth, right: part };
}

function* values(tree) {
  if (tree === null) return;
  yield* values(tree.left);
  yield tree.value;
  yield* values(tree.right);
}

function sumUntil(tree, limit) {
  let sum = 0;
  for (const number of values(tree)) {
    sum += number;
    if (sum >= limit) break;
  }
  return sum;
}

const tree = made(size);
const limit = 3 * 2 ** (size - 1);
run(() => sumUntil(tree, limit));
