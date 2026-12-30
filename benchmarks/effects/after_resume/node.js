import { run, size } from "../../shared/rounds.js";

// What comes after a step waits until all later steps are done: a call that is not the last thing.
function result(count, last) {
  if (count === 0) return last;
  const later = result(count - 1, last);
  return ((count - 1) * 503 + later * 37) % 1009;
}

run(() => {
  let last = 42;
  for (let round = 0; round < size; round++) last = result(1000, last);
  return last;
});
