import { run, size } from "../../shared/rounds.js";

const number = (value) => ({ kind: "number", value });
const variable = { kind: "variable" };
const power = (f, g) => ({ kind: "power", f, g });
const logarithm = (f) => ({ kind: "logarithm", f });
const is = (expression, value) => expression.kind === "number" && expression.value === value;

function sum(f, g) {
  if (f.kind === "number" && g.kind === "number") return number(f.value + g.value);
  if (is(f, 0)) return g;
  if (is(g, 0)) return f;
  return { kind: "sum", f, g };
}

function product(f, g) {
  if (f.kind === "number" && g.kind === "number") return number(f.value * g.value);
  if (is(f, 0) || is(g, 0)) return number(0);
  if (is(f, 1)) return g;
  if (is(g, 1)) return f;
  return { kind: "product", f, g };
}

function derivative(expression) {
  const { kind, f, g } = expression;
  switch (kind) {
    case "number":
      return number(0);
    case "variable":
      return number(1);
    case "sum":
      return sum(derivative(f), derivative(g));
    case "product":
      return sum(product(f, derivative(g)), product(g, derivative(f)));
    case "power":
      return product(
        expression,
        sum(
          product(product(g, derivative(f)), power(f, number(-1))),
          product(logarithm(f), derivative(g)),
        ),
      );
    case "logarithm":
      return product(derivative(f), power(f, number(-1)));
  }
}

function parts({ kind, f, g }) {
  switch (kind) {
    case "number":
    case "variable":
      return 1;
    case "logarithm":
      return parts(f) + 1;
    default:
      return parts(f) + parts(g) + 1;
  }
}

run(() => {
  let expression = power(variable, variable);
  for (let round = 0; round < size; round++) expression = derivative(expression);
  return parts(expression);
});
