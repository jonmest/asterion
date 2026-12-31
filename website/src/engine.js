// Runs the compiler beside the page, so that the page never waits for it.

let ready;
const load = () => (ready ??= WebAssembly.instantiateStreaming(fetch("engine.wasm"), {}).then((it) => it.instance.exports));

onmessage = async ({ data: { id, files, tests } }) => {
  try {
    const compiler = await load();
    const bytes = new TextEncoder().encode(JSON.stringify(files));
    const place = compiler.room(bytes.length);
    new Uint8Array(compiler.memory.buffer, place, bytes.length).set(bytes);
    const start = performance.now();
    compiler.compile(tests ? 1 : 0);
    const time = performance.now() - start;
    const answer = new Uint8Array(compiler.memory.buffer, compiler.answer(), compiler.answer_length());
    postMessage({ id, time, ...JSON.parse(new TextDecoder().decode(answer)) });
  } catch (error) {
    // A compiler that stopped in the middle cannot be used again.
    ready = undefined;
    postMessage({ id, problem: String(error) });
  }
};
