import { run, size } from "../../shared/rounds.js";

function stays(x, y) {
  let real = 0;
  let imaginary = 0;
  for (let round = 0; round < 50; round++) {
    const next = real * real - imaginary * imaginary + x;
    imaginary = 2 * real * imaginary + y;
    real = next;
    if (real * real + imaginary * imaginary > 4) return false;
  }
  return true;
}

function inside(size) {
  const place = (at) => (2 * at) / size;
  let count = 0;
  for (let row = 0; row < size; row++) {
    for (let column = 0; column < size; column++) {
      if (stays(place(column) - 1.5, place(row) - 1)) count++;
    }
  }
  return count;
}

run(() => inside(size));
