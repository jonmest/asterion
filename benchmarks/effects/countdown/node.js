import { run, size } from "../../shared/rounds.js";

class Kept {
  constructor(value) {
    this.value = value;
  }

  get() {
    return this.value;
  }

  set(value) {
    this.value = value;
  }
}

function countDown(state) {
  let steps = 0;
  while (state.get() > 0) {
    const value = state.get();
    state.set(value - 1 - (value % 3));
    steps++;
  }
  return steps;
}

run(() => countDown(new Kept(size)));
