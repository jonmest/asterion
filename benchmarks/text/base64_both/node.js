import { numbers, run, size } from "../../shared/rounds.js";

const bytes = Buffer.from(numbers(size, 256));
run(() => {
  const text = bytes.toString("base64");
  const back = Buffer.from(text, "base64");
  return `${text.length}/${back.length}/${back[Math.floor(back.length / 2)]}`;
});
