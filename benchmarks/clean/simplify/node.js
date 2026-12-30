import { run, size } from "../../shared/rounds.js";

const number = (value) => ({ kind: "number", value });
const sum = (one, other) => ({ kind: "sum", one, other });
const product = (one, other) => ({ kind: "product", one, other });

function made(depth, value) {
  if (depth === 0) return value % 3 === 0 ? { kind: "variable", name: value % 5 } : number(value % 7);
  if (depth % 4 === 0) return product(made(depth - 1, value + 1), made(depth - 1, value + 2));
  return sum(made(depth - 1, value + 1), made(depth - 1, (value * 2) % 1000));
}

const isNumber = (expression) => expression.kind === "number";
const endsWithNumber = (expression) => expression.kind === "sum" && isNumber(expression.other);

// The same with all numbers of a sum or a product at its end.
function ordered(expression) {
  if (expression.kind === "sum") return orderedSum(ordered(expression.one), ordered(expression.other));
  if (expression.kind === "product") {
    const one = ordered(expression.one);
    const other = ordered(expression.other);
    if (isNumber(one) && isNumber(other)) return number((one.value * other.value) % 1000);
    return isNumber(one) ? product(other, one) : product(one, other);
  }
  return expression;
}

function orderedSum(one, other) {
  const together = (a, b) => number((a.value + b.value) % 1000);
  if (isNumber(one) && isNumber(other)) return together(one, other);
  if (isNumber(one) && endsWithNumber(other)) return sum(other.one, together(one, other.other));
  if (endsWithNumber(one) && isNumber(other)) return sum(one.one, together(one.other, other));
  if (endsWithNumber(one) && endsWithNumber(other)) {
    return sum(sum(one.one, other.one), together(one.other, other.other));
  }
  return isNumber(one) ? sum(other, one) : sum(one, other);
}

function parts(expression) {
  return "one" in expression ? parts(expression.one) + parts(expression.other) + 1 : 1;
}

run(() => {
  const expression = made(size, 1);
  return `${parts(expression)}/${parts(ordered(expression))}`;
});
