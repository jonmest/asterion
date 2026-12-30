import { run, size } from "../../shared/rounds.js";

// Rows of dollar signs that get longer, each with a line end after it.
function* input(rows) {
  for (let row = 0; row <= rows; row++) {
    for (let left = row; left > 0; left--) yield "$";
    yield "\n";
  }
}

function parse(input, found) {
  let count = 0;
  for (const next of input) {
    if (next === "$") {
      count++;
    } else if (next === "\n") {
      found(count);
      count = 0;
    } else {
      return;
    }
  }
}

run(() => {
  let sum = 0;
  parse(input(size), (count) => {
    sum += count;
  });
  return sum;
});
