import { run, size } from "../../shared/rounds.js";

function turn(items, count) {
  for (let low = 0, high = count - 1; low < high; low++, high--) {
    const item = items[low];
    items[low] = items[high];
    items[high] = item;
  }
}

function turns(original) {
  const order = original.slice();
  let turns = 0;
  while (order[0] !== 0) {
    turn(order, order[0] + 1);
    turns++;
  }
  return turns;
}

// Makes the next order, or says that there is none.
function next(order, left) {
  for (let place = 1; place < order.length; place++) {
    const first = order[0];
    for (let at = 0; at < place; at++) order[at] = order[at + 1];
    order[place] = first;
    if (left[place] > 0) {
      left[place]--;
      return true;
    }
    left[place] = place;
  }
  return false;
}

run(() => {
  const order = Array.from({ length: size }, (_, number) => number);
  const left = order.slice();
  let sum = 0;
  let most = 0;
  let sign = 1;
  do {
    const count = turns(order);
    most = Math.max(most, count);
    sum += sign * count;
    sign = -sign;
  } while (next(order, left));
  return `${sum}/${most}`;
});
