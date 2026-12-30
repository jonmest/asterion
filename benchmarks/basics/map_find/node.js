import { numbers, run, size } from "../../shared/rounds.js";

function sum(prices, words) {
  let sum = 0;
  for (const word of words) sum += prices.get(word) ?? 1;
  return sum;
}

const input = numbers(size, 1000000);
const words = input.map((number) => `key ${number}`);
const known = input.filter((number) => number % 2 === 0);
const prices = new Map(known.map((number) => [`key ${number}`, number]));
run(() => sum(prices, words));
