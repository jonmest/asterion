import { run, size } from "../../shared/rounds.js";

const plus = (amount) => (number) => number + amount;
const times = (factor) => (number) => number * factor;
const twice = (change, number) => change(change(number));

function changed(steps, size) {
  let number = 1;
  for (let round = 0; round < size; round++) {
    for (const step of steps) number = step(number);
    number = twice((old) => (old + round) % 1000003, number);
  }
  return number;
}

const steps = [plus(3), times(7), plus(-1), times(2)];
run(() => changed(steps, size));
