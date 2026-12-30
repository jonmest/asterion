import { numbers, run, size } from "../../shared/rounds.js";

const compare = (one, other) => (one < other ? -1 : one > other ? 1 : 0);

const people = numbers(size, 1000000).map((id) => ({ id, name: `name ${id % 1000}`, age: id % 80 }));
run(() => {
  const sorted = people.toSorted((one, other) => one.age - other.age || compare(one.name, other.name));
  return sorted.reduce((sum, person) => (sum * 31 + person.age + person.name.length) % 1000003, 0);
});
