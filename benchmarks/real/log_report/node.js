import { numbers, run, size } from "../../shared/rounds.js";

function readLine(line) {
  const fields = line.split(" ");
  if (fields.length !== 5) return null;
  const [, , path, status, time] = fields;
  if (!/^\d+$/.test(status) || !/^\d+ms$/.test(time)) return null;
  return { path: path.split("?")[0], status: Number(status), milliseconds: Number.parseInt(time, 10) };
}

function countBy(entries, key) {
  const counts = new Map();
  for (const entry of entries) counts.set(key(entry), (counts.get(key(entry)) ?? 0) + 1);
  return [...counts];
}

// The time that so many of a hundred requests did not take longer than. The times are sorted.
const percentile = (times, percent) => times[Math.floor(Math.max(times.length * percent, 1) / 100)] ?? 0;

function report(log) {
  const entries = log
    .split("\n")
    .map(readLine)
    .filter((entry) => entry !== null);
  const busiest = countBy(entries, (entry) => entry.path)
    .sort(([path, count], [other, otherCount]) => otherCount - count || (path < other ? -1 : 1))
    .slice(0, 3);
  const statuses = countBy(entries, (entry) => entry.status).sort(([one], [other]) => one - other);
  const times = entries.map((entry) => entry.milliseconds).sort((one, other) => one - other);
  return [
    ...busiest.concat(statuses).map(([name, count]) => `${name}=${count}`),
    `p50=${percentile(times, 50)}`,
    `p99=${percentile(times, 99)}`,
  ];
}

function line(number) {
  if (number % 50 === 0) return "the server was started again";
  const method = number % 3 === 0 ? "POST" : "GET";
  const path = Math.floor(((number % 1000) * (number % 1000)) / 5000);
  const query = number % 4 === 0 ? `?page=${number % 9}` : "";
  const status = number % 37 === 0 ? 500 : 200 + (number % 2) * 104;
  return `2026-12-01T10:00:00Z ${method} /books/${path}${query} ${status} ${number % 300}ms`;
}

const log = numbers(size, 1000000).map(line).join("\n");
run(() => report(log).join(","));
