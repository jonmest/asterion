import { numbers, run, size } from "../../shared/rounds.js";

const order = (number) => ({
  id: number,
  customer: `customer ${number}`,
  note: number % 4 === 0 ? `say "please" to customer ${number}` : null,
  is_paid: number % 2 === 0,
  lines: Array.from({ length: (number % 3) + 1 }, (_, at) => ({
    product: `product ${at}`,
    count: at + 1,
    price: (number % 100) + 0.25,
  })),
});

// JavaScript has no types to check, so what comes out is taken as it is.
function total(orders) {
  let sum = 0;
  for (const order of orders) {
    if (order.is_paid && order.note !== null) for (const line of order.lines) sum += line.price * line.count;
  }
  return sum;
}

const text = JSON.stringify(numbers(size, 100000).map(order));
run(() => total(JSON.parse(text)).toFixed(2));
