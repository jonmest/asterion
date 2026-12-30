import { run, size } from "../../shared/rounds.js";

function emitAll(count, emit) {
  for (let number = 0; number < count; number++) emit(number);
}

run(() => {
  let sum = 0;
  emitAll(size, (number) => {
    sum = (sum * 31 + number) % 1000003;
  });
  return sum;
});
