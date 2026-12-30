import { run, size } from "../../shared/rounds.js";

function steps(number) {
  let steps = 0;
  while (number !== 1) {
    number = number % 2 === 0 ? number / 2 : 3 * number + 1;
    steps++;
  }
  return steps;
}

run(() => {
  let sum = 0;
  for (let start = 1; start <= size; start++) sum += steps(start);
  return sum;
});
