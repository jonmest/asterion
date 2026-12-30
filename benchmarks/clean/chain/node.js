import { numbers, run, size } from "../../shared/rounds.js";

const income = (orders) =>
  orders
    .filter((order) => order.isPaid)
    .map((order) => order.total * 2)
    .reduce((sum, total) => sum + total, 0);

const orders = numbers(size, 1000).map((number) => ({ total: number, isPaid: number % 3 !== 0 }));
run(() => income(orders));
