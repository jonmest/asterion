import { numbers, run, size } from "../../shared/rounds.js";

function work(numbers) {
  const tripled = numbers.map((number) => number * 3);
  const even = tripled.filter((number) => number % 2 === 0);
  const sum = even.reduce((sum, number) => sum + number, 0);
  return sum + tripled.length + even.length;
}

const input = numbers(size, 1000);
run(() => work(input));
