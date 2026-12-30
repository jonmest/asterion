import { run, size } from "../../shared/rounds.js";

function fits(row, queens) {
  return queens.every((queen, at) => {
    const away = queens.length - at;
    return row !== queen && row !== queen + away && row !== queen - away;
  });
}

function ways(columns, queens) {
  if (columns === 0) return 1;
  let sum = 0;
  for (let row = 0; row < size; row++) {
    if (!fits(row, queens)) continue;
    queens.push(row);
    sum += ways(columns - 1, queens);
    queens.pop();
  }
  return sum;
}

run(() => ways(size, []));
