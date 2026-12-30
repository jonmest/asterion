import { numbers, run, size } from "../../shared/rounds.js";

// The usual cache of JavaScript: a `Map` keeps its keys in the order in which they came in.
class Cache {
  #entries = new Map();

  constructor(most) {
    this.most = most;
  }

  get(key) {
    return this.#entries.get(key);
  }

  put(key, value) {
    this.#entries.delete(key);
    this.#entries.set(key, value);
    if (this.#entries.size > this.most) this.#entries.delete(this.#entries.keys().next().value);
  }
}

const wanted = numbers(size, 2000).map((number) => Math.floor((number * number) / 2000));
run(() => {
  const cache = new Cache(500);
  let hits = 0;
  for (const number of wanted) {
    const found = cache.get(number);
    if (found !== undefined) hits++;
    cache.put(number, found ?? number * number);
  }
  return hits;
});
