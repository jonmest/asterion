// What programs need while they run. `$` cannot be a name in Asterion.
const $ = (() => {
  class Panic extends Error {}

  // Whether the program has a bug, so that nothing else should run.
  let hasPanicked = false;

  const panic = (message) => {
    hasPanicked = true;
    throw new Panic(message);
  };

  // Checks the result of a calculation. JavaScript has a second zero, `-0`, which becomes `0`.
  const integer = (type, smallest, largest) => (value) => {
    if (value < smallest || value > largest) panic(`the result does not fit \`${type}\``);
    return value === 0 ? 0 : value;
  };

  const checkDivisor = (divisor) => {
    if (divisor === 0 || divisor === 0n) panic("division by zero");
  };

  // Leaves the code in the `handle` that `owner` belongs to.
  class Stop {
    constructor(owner, value) {
      this.owner = owner;
      this.value = value;
    }
  }

  // Runs code with handlers. A clause that returns a value continues the code with it, and one that
  // calls `stop` does not. A clause that does something after `resume` is a generator. It waits here
  // until the code is done, and then gets the result. If a handler further out stops the code, the
  // clauses that wait are stopped as well.
  const handle = (handlers, run, finish = (value) => value) => {
    const owner = {};
    const waiting = [];
    const stop = (value) => {
      throw new Stop(owner, value);
    };
    const pause =
      (clause) =>
      (...values) => {
        const running = clause(...values);
        const { value, done } = running.next();
        if (done) stop(value);
        waiting.push(running);
        return value;
      };
    const start = () => {
      let value;
      try {
        value = run(...handlers(stop, pause));
      } catch (error) {
        if (error instanceof Stop && error.owner === owner) return error.value;
        throw error;
      }
      return finish(value);
    };
    let next = () => start();
    while (true) {
      let result;
      let stopped;
      try {
        result = next();
      } catch (error) {
        stopped = error;
      }
      const clause = waiting.pop();
      if (clause === undefined) {
        if (stopped !== undefined) throw stopped;
        return result;
      }
      next = () => (stopped === undefined ? clause.next(result) : clause.throw(stopped)).value;
    }
  };

  // Runs the deferred code of a block, the last one first. A handler further out cannot stop it.
  const cleanUp = (deferred) => {
    while (deferred.length > 0 && !hasPanicked) {
      try {
        deferred.pop()();
      } catch (error) {
        if (error instanceof Stop) panic("a handler stopped the code of a `defer`");
        throw error;
      }
    }
  };

  // A value in a message.
  const show = (value) => {
    if (value === undefined) return "()";
    if (typeof value === "string") return JSON.stringify(value);
    if (typeof value === "function") return "a function";
    if (typeof value !== "object") return String(value);
    if (Array.isArray(value)) return `(${value.map(show).join(", ")})`;
    const { tag, ...fields } = value;
    if (tag === "Link") return `[${show(value._0)}${value._1.tag === "Link" ? ", ..." : ""}]`;
    const names = Object.keys(fields);
    if (names.length === 0) return tag ?? "{}";
    if (names[0] === "_0") return `${tag}(${names.map((name) => show(fields[name])).join(", ")})`;
    const parts = names.map((name) => `${name.replace("$", "")}: ${show(fields[name])}`);
    return `${tag === undefined ? "" : `${tag} `}{ ${parts.join(", ")} }`;
  };

  // Why a test fails, or nothing if it passes. `effects` are the ways in which it can fail.
  const problem = (run, effects) => {
    hasPanicked = false;
    const fail = (stop) => [{ raise: (error) => stop(`it failed with ${show(error)}`) }];
    const start = (handler) => {
      run(Object.fromEntries(effects.map((name) => [name, handler])));
    };
    try {
      return handle(fail, start);
    } catch (error) {
      if (error instanceof Panic) return error.message;
      if (error instanceof RangeError) return "the program ran out of stack";
      throw error;
    }
  };

  return {
    panic,
    i8: integer("i8", -128, 127),
    i16: integer("i16", -32768, 32767),
    i32: integer("i32", -2147483648, 2147483647),
    i64: integer("i64", -9223372036854775808n, 9223372036854775807n),
    u8: integer("u8", 0, 255),
    u16: integer("u16", 0, 65535),
    u32: integer("u32", 0, 4294967295),
    u64: integer("u64", 0n, 18446744073709551615n),
    usize: integer("usize", 0, Number.MAX_SAFE_INTEGER),

    // A list consists of the variants of `List` in the prelude.
    list: (elements, rest = { tag: "Empty" }) =>
      elements.reduceRight((rest, first) => ({ tag: "Link", _0: first, _1: rest }), rest),

    handle,
    cleanUp,

    // `try`. Gives the variants of `Result` in the prelude.
    attempt: (run) =>
      handle(
        (stop) => [{ raise: (error) => stop({ tag: "Err", _0: error }) }],
        run,
        (value) => ({ tag: "Ok", _0: value }),
      ),

    // Makes the handlers of a caller findable under `mark`, also after code inside has added its own.
    mark: (handlers = {}, mark) => {
      if (mark in handlers) return handlers;
      const marked = { ...handlers };
      marked[mark] = marked;
      return marked;
    },

    // The text of several effects, in which their order does not matter.
    row: (effects) => `{${[...new Set(effects)].sort().join(", ")}}`,

    // Taking the remainder away first makes the division exact.
    divide: (left, right) => {
      checkDivisor(right);
      return (left - (left % right)) / right;
    },
    remainder: (left, right) => {
      checkDivisor(right);
      return left % right;
    },

    // Runs all tests, also after one fails.
    test: (tests) => {
      let passed = 0;
      for (const { name, effects = [], run } of tests) {
        const message = problem(run, effects);
        if (message === undefined) passed += 1;
        console.log(message === undefined ? `ok ${name}` : `failed ${name}: ${message}`);
      }
      console.log(`${passed} of ${tests.length} tests passed`);
      if (passed < tests.length) process.exitCode = 1;
    },
  };
})();
