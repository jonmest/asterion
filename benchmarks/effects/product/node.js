import { run, size } from "../../shared/rounds.js";

class Stop extends Error {
  constructor(result) {
    super("the product is known");
    this.result = result;
  }
}

// With a 0 in the list, the result is `otherwise`.
function product(numbers, at, otherwise) {
  if (at === numbers.length) return 1;
  if (numbers[at] === 0) throw new Stop(otherwise);
  return (numbers[at] * product(numbers, at + 1, otherwise)) % 1000003;
}

function whole(numbers, otherwise) {
  try {
    return product(numbers, 0, otherwise);
  } catch (stop) {
    if (stop instanceof Stop) return stop.result;
    throw stop;
  }
}

const numbers = Array.from({ length: 1001 }, (_, at) => 1000 - at);
run(() => {
  let last = 0;
  for (let round = 0; round < size; round++) last = (whole(numbers, last) * 31 + round) % 1009;
  return last;
});
