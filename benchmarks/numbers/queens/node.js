import { run, size } from "../../shared/rounds.js";

function ways(all, columns, left, right) {
  if (columns === all) return 1;
  let sum = 0;
  let free = all & ~(columns | left | right);
  while (free !== 0) {
    const place = free & -free;
    free ^= place;
    sum += ways(all, columns | place, (left | place) << 1, (right | place) >> 1);
  }
  return sum;
}

run(() => ways((1 << size) - 1, 0, 0, 0));
