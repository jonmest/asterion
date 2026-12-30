import { run, size } from "../../shared/rounds.js";

function fibonacci(number) {
  return number < 2 ? number : fibonacci(number - 1) + fibonacci(number - 2);
}

run(() => fibonacci(size));
