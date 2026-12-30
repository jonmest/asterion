import { numbers, run, size } from "../../shared/rounds.js";

function mixed(numbers, places) {
  const mixed = numbers.slice();
  const counts = Array(1000).fill(0);
  for (let at = 0; at < mixed.length; at++) {
    const other = places[at] % (at + 1);
    const number = mixed[at];
    mixed[at] = mixed[other];
    mixed[other] = number;
    counts[number % 1000]++;
  }
  return mixed[0] + mixed[Math.floor(mixed.length / 2)] * 7 + counts[42] * 11;
}

const input = numbers(size, 1000000);
const places = input.toReversed();
run(() => mixed(input, places));
