import { run, size } from "../../shared/rounds.js";

const matrix = (size, change) =>
  Array.from({ length: size }, (_, row) => Array.from({ length: size }, (_, column) => change(row, column)));

function times(one, other) {
  const columns = other.map((_, at) => other.map((row) => row[at]));
  return one.map((row) =>
    columns.map((column) => {
      let sum = 0;
      for (let at = 0; at < row.length; at++) sum += row[at] * column[at];
      return sum;
    }),
  );
}

const one = matrix(size, (row, column) => (row - column) / 10);
const other = matrix(size, (row, column) => (row + column) / 100);
run(() => {
  const product = times(one, other);
  const middle = Math.floor(size / 2);
  return `${product[middle][middle].toFixed(3)}/${product[0][1].toFixed(3)}`;
});
