import { run, size } from "../../shared/rounds.js";

const fits = ({ a, b, c }, sum) => a + b + c === sum;

function search(size, sum, found) {
  for (let a = 1; a <= size; a++) {
    for (let b = 1; b < a; b++) {
      for (let c = 1; c < b; c++) {
        const triple = { a, b, c };
        if (fits(triple, sum)) found(triple);
      }
    }
  }
}

run(() => {
  let total = 0;
  search(size, size, ({ a, b, c }) => {
    total = (total + 53 * a + 2809 * b + 148877 * c) % 1000000007;
  });
  return total;
});
