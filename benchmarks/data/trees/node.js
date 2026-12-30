import { run, size } from "../../shared/rounds.js";

function tree(depth) {
  return depth === 0 ? { left: null, right: null } : { left: tree(depth - 1), right: tree(depth - 1) };
}

function leaves({ left, right }) {
  return left === null ? 1 : leaves(left) + leaves(right);
}

const kept = tree(size);
run(() => {
  let sum = leaves(kept);
  for (let less = 0; less < 8; less++) sum += leaves(tree(size - (less % 3)));
  return sum;
});
