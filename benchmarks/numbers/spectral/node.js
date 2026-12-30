import { run, size } from "../../shared/rounds.js";

const cell = (row, column) => 1 / (((row + column) * (row + column + 1)) / 2 + row + 1);
const turned = (row, column) => cell(column, row);

function times(vector, cell) {
  return vector.map((_, row) => {
    let sum = 0;
    for (let column = 0; column < vector.length; column++) sum += cell(row, column) * vector[column];
    return sum;
  });
}

const timesBoth = (vector) => times(times(vector, cell), turned);
const product = (one, other) => one.reduce((sum, number, at) => sum + number * other[at], 0);

function norm(size) {
  let first = Array(size).fill(1);
  let second = [];
  for (let round = 0; round < 10; round++) {
    second = timesBoth(first);
    first = timesBoth(second);
  }
  return Math.sqrt(product(first, second) / product(second, second));
}

run(() => norm(size).toFixed(9));
