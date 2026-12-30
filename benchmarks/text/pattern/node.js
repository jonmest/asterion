import { numbers, run, size } from "../../shared/rounds.js";

function slowTime(log) {
  let count = 0;
  let time = 0;
  for (const [, , , status, milliseconds] of log.matchAll(/(GET|POST) (\/[a-z]+)\/\d+ (\d{3}) (\d+)ms/g)) {
    if (status === "500") count++;
    time += Number.parseInt(milliseconds, 10);
  }
  return `${count}/${time}`;
}

function line(number) {
  const method = number % 3 === 0 ? "POST" : "GET";
  const status = number % 11 === 0 ? 500 : 200;
  return `2026-12-01T10:00:00Z info ${method} /books/${number} ${status} ${number % 300}ms from 10.0.0.${number % 250}`;
}

const log = numbers(size, 100000).map(line).join("\n");
run(() => slowTime(log));
