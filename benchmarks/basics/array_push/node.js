import { run, size } from "../../shared/rounds.js";

function collected(size) {
  const found = [];
  for (let number = 0; number < size; number++) {
    if (number % 3 !== 0) found.push((number * number) % 1000);
  }
  return found;
}

run(() => {
  const found = collected(size);
  return `${found.length}/${found[Math.floor(found.length / 2)]}`;
});
