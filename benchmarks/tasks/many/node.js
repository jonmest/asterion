import { run, size } from "../../shared/rounds.js";

// All of it runs on one core: Node has no other tasks but those that wait.
const work = async (number) => (number * number) % 1000;

run(async () => {
  const tasks = Array.from({ length: size }, (_, number) => work(number));
  const results = await Promise.all(tasks);
  return results.reduce((sum, result) => sum + result, 0);
});
