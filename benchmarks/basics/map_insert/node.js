import { numbers, run, size } from "../../shared/rounds.js";

function counted(words) {
  const counts = new Map();
  for (const word of words) counts.set(word, (counts.get(word) ?? 0) + 1);
  return counts;
}

const words = numbers(size, size * 2).map((number) => `key ${number}`);
run(() => counted(words).size);
