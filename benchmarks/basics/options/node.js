import { run, size } from "../../shared/rounds.js";

const half = (number) => (number % 2 === 0 ? number / 2 : undefined);

function quarter(number) {
  const halved = half(number);
  return halved === undefined ? undefined : half(halved);
}

run(() => {
  let sum = 0;
  for (let number = 0; number < size; number++) sum += quarter(number) ?? 1;
  return sum;
});
