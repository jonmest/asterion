import { numbers, run, size } from "../../shared/rounds.js";

function total(text) {
  let total = 0;
  for (const line of text.split("\n")) {
    const fields = line.split(";");
    if (fields.length !== 3) continue;
    const count = Number.parseInt(fields[1], 10);
    const price = Number.parseInt(fields[2].trim(), 10);
    if (Number.isNaN(count) || Number.isNaN(price)) continue;
    total += count * price;
  }
  return total;
}

const lines = numbers(size, 100000).map((number) =>
  number % 50 === 0 ? "# a remark" : `item ${number};${number % 9}; ${number % 1000} `,
);
const text = lines.join("\n");
run(() => total(text));
