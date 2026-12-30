// What `rounds.ast` says, for Node.

/** How large the work is. */
export const size = Number(process.argv[2]);

/** Numbers from 0 up to `below` that look like chance and are the same in every language. */
export function numbers(count, below) {
  let seed = 42;
  return Array.from({ length: count }, () => {
    seed = (seed * 16807) % 2147483647;
    return seed % below;
  });
}

/** Does the work until the time is over. It may be `async`. */
export async function run(work) {
  const most = Number(process.argv[3]);
  const least = most === 0 ? 1 : 3;
  const start = performance.now();
  for (let done = 0; done < least || performance.now() - start < most; done++) {
    const before = performance.now();
    let result = work();
    if (result instanceof Promise) result = await result;
    const time = performance.now() - before;
    console.log(`${Math.round(time * 1000)} ${result}`);
  }
}
