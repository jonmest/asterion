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

const orders = numbers(size, 100000).map(order);
run(() => JSON.stringify(orders).length);
