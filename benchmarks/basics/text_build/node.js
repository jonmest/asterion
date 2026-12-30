import { numbers, run, size } from "../../shared/rounds.js";

function line({ id, customer, total }) {
  const cents = String(total % 100).padStart(2, "0");
  return `order ${id} of ${customer}: ${Math.floor(total / 100)}.${cents} EUR`;
}

const orders = numbers(size, 100000).map((number) => ({
  id: number,
  customer: `customer ${number % 100}`,
  total: number * 7,
}));
run(() => orders.map(line).join("\n").length);
