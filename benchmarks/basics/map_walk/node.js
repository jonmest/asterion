import { numbers, run, size } from "../../shared/rounds.js";

const prices = new Map(numbers(size, 1000000000).map((number) => [number, number % 100]));
run(() => {
  let sum = 0;
  for (const [item, price] of prices) if (item % 3 === 0) sum += price;
  return sum;
});
