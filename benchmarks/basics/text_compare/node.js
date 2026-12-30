import { numbers, run, size } from "../../shared/rounds.js";

function matching(names, wanted) {
  let sum = 0;
  for (const name of names) {
    if (name === wanted) sum += 1;
    if (name < wanted) sum += 2;
    if (name.startsWith("image 1")) sum += 3;
    if (name.endsWith(".png")) sum += 4;
    if (name.includes("77")) sum += 5;
  }
  return sum;
}

const names = numbers(size, 10000).map((number) => `image ${number}.${number % 3 === 0 ? "png" : "jpeg"}`);
run(() => matching(names, "image 4242.png"));
