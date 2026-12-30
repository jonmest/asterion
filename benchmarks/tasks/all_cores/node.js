import { once } from "node:events";
import { availableParallelism } from "node:os";
import { isMainThread, parentPort, Worker } from "node:worker_threads";

function steps(number) {
  let steps = 0;
  while (number !== 1) {
    number = number % 2 === 0 ? number / 2 : 3 * number + 1;
    steps++;
  }
  return steps;
}

function part({ from, size }) {
  let sum = 0;
  for (let start = from; start < from + size; start++) sum += steps(start);
  return sum;
}

if (isMainThread) {
  const { run, size } = await import("../../shared/rounds.js");
  // Starting a worker takes long, so they are kept, and each takes the next part when it is done.
  const workers = Array.from({ length: availableParallelism() }, () => new Worker(new URL(import.meta.url)));
  await run(async () => {
    let next = 0;
    let sum = 0;
    const work = async (worker) => {
      while (next < 64) {
        worker.postMessage({ from: next++ * size + 1, size });
        const [result] = await once(worker, "message");
        sum += result;
      }
    };
    await Promise.all(workers.map(work));
    return sum;
  });
  for (const worker of workers) worker.terminate();
} else {
  parentPort.on("message", (message) => parentPort.postMessage(part(message)));
}
