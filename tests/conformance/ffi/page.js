export const pair = () => [1, "one"];
export const maybe = (which) => [null, undefined, 5][which];
export const parsed = (text) =>
  Number.isNaN(Number(text)) ? { tag: "Err", _0: `not a number: ${text}` } : { tag: "Ok", _0: Number(text) };
export const shapes = () => [{ tag: "Dot" }, { tag: "Circle", _0: 1.5 }, { tag: "Box", width: 2, height: 3 }];
export const tree = () => ({
  name: "a",
  children: [{ name: "b", children: [] }, { name: "c", children: [{ name: "d", children: [] }] }],
});
export const chain = (length) => {
  let node = { value: 0, next: null };
  for (let position = 1; position < length; position += 1) node = { value: position, next: node };
  return node;
};
export const adder = (by) => (number, more) => number + by + (more ?? 0);
export const shown = (pair, shape, missing) => JSON.stringify([pair, shape, missing]);
export const call = (handlers) =>
  `${handlers.on_shape({ tag: "Circle", _0: 3 })} ${handlers.on_pair([4, "x"])} ${handlers.on_pair([4, "none"])}`;
export const same = (value) => value;
let keptArray = [];
export const keep_array = (items) => {
  keptArray = items;
};
export const kept_array = () => keptArray;
export const call_now = (run) => run(1);
export const call_later = (run) => {
  setTimeout(() => run(1), 1);
};
export const call_swallowing = (run) => {
  try {
    run(1);
  } catch {}
};
export const call_made = (make) => make()() + make()();
export const call_failing = (run) => run(1);
export const answer_soon = (value) => Promise.resolve(value + 1);
