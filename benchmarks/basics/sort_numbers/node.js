import { numbers, run, size } from "../../shared/rounds.js";

const input = numbers(size, 1000000);
run(() => {
  const sorted = input.toSorted((one, other) => one - other);
  return `${sorted[0]}/${sorted[Math.floor(sorted.length / 2)]}/${sorted[sorted.length - 1]}`;
});
