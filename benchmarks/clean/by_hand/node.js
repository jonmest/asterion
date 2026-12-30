import { numbers, run, size } from "../../shared/rounds.js";

function income(orders) {
  let sum = 0;
  for (const order of orders) if (order.isPaid) sum += order.total * 2;
  return sum;
}

const orders = numbers(size, 1000).map((number) => ({ total: number, isPaid: number % 3 !== 0 }));
run(() => income(orders));
