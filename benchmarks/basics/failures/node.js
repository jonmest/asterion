import { run, size } from "../../shared/rounds.js";

class SoldOut extends Error {
  constructor(item) {
    super(`${item} is sold out`);
    this.item = item;
  }
}

class TooMany extends Error {}

function inStock(item) {
  if (item % 100 === 99) throw new SoldOut(item);
  return item % 7;
}

function price(item) {
  const count = inStock(item);
  if (count > 6) throw new TooMany();
  return count * 3 + 1;
}

run(() => {
  let sum = 0;
  let missing = 0;
  for (let item = 0; item < size; item++) {
    try {
      sum += price(item);
    } catch (problem) {
      if (problem instanceof SoldOut) missing += problem.item % 10;
      else if (problem instanceof TooMany) missing++;
      else throw problem;
    }
  }
  return `${sum}/${missing}`;
});
