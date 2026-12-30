import { numbers, run, size } from "../../shared/rounds.js";

function area(shape) {
  switch (shape.kind) {
    case "circle":
      return shape.radius * shape.radius * 3;
    case "square":
      return shape.side * shape.side;
    case "rectangle":
      return shape.width * shape.height;
    default:
      return 0;
  }
}

function shapeOf(number) {
  const length = number % 100;
  switch (number % 4) {
    case 0:
      return { kind: "circle", radius: length };
    case 1:
      return { kind: "square", side: length };
    case 2:
      return { kind: "rectangle", width: length, height: 2 };
    default:
      return { kind: "nothing" };
  }
}

const shapes = numbers(size, 100000).map(shapeOf);
run(() => {
  let total = 0;
  for (const shape of shapes) total += area(shape);
  return total;
});
