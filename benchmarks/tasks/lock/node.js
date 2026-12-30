import { run, size } from "../../shared/rounds.js";

// Node runs one thing at a time, so nobody needs a lock. The tasks let others go first after every number.
run(async () => {
  let total = 0;
  const work = async () => {
    for (let number = 0; number < size; number++) {
      total += number % 7;
      await null;
    }
  };
  await Promise.all(Array.from({ length: 100 }, work));
  return total;
});
