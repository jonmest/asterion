import { numbers, run, size } from "../../shared/rounds.js";

function mostCommon(text, count) {
  const counts = new Map();
  for (const word of text.toLowerCase().split(/\s+/)) counts.set(word, (counts.get(word) ?? 0) + 1);
  return [...counts]
    .sort(([word, times], [other, otherTimes]) => otherTimes - times || (word < other ? -1 : 1))
    .slice(0, count);
}

const words = numbers(size, 3000).map((number) => {
  const word = `word${Math.floor((number * number) / 3000)}`;
  return number % 7 === 0 ? word.toUpperCase() : word;
});
const text = words.join(" ");
run(() =>
  mostCommon(text, 3)
    .map(([word, times]) => `${word}:${times}`)
    .join(","),
);
