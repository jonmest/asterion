import { run, size } from "../../shared/rounds.js";

function primes(limit) {
  const crossed = new Uint8Array(limit);
  let found = 0;
  for (let number = 2; number < limit; number++) {
    if (crossed[number]) continue;
    found++;
    for (let multiple = number * number; multiple < limit; multiple += number) crossed[multiple] = 1;
  }
  return found;
}

run(() => primes(size));
