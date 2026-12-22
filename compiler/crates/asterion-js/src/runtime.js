// What programs need while they run. `$` cannot be a name in Asterion.
//
// A program gets only the parts of this file that it uses (PKG-23). A line `// part: <name>`
// starts a part, and `needs:` names the other parts whose names it uses, which a test checks.
// `Object.assign(exported, { ... })` gives the names of `$` that the compiled program uses, one on
// each line, and `Object.assign(system, { ... })` the handlers of system effects. Comments that fill
// a whole line are left out of the program.
const $ = (() => {
  // part: core
  // `asterion run` gives the path of its temporary script, only if the program was too large for
  // the environment of Node. Node removes the file once the program starts (PRG-05).
  const runScript = globalThis.process?.env?.ASTERION_RUN_SCRIPT;
  if (runScript !== undefined) {
    delete globalThis.process.env.ASTERION_RUN_SCRIPT;
    try {
      globalThis.process.getBuiltinModule?.("node:fs")?.unlinkSync(runScript);
    } catch {
      // The command removes it when Node exits.
    }
  }
  // When `asterion` runs Node as a child, it keeps a loopback connection open. When the
  // connection closes, the parent is gone and Node ends with it (PRG-05).
  const runParent = globalThis.process?.env?.ASTERION_RUN_PARENT;
  if (runParent !== undefined) {
    delete globalThis.process.env.ASTERION_RUN_PARENT;
    const net = globalThis.process.getBuiltinModule?.("node:net");
    if (net !== undefined) {
      const socket = net.connect({ host: "127.0.0.1", port: Number(runParent) });
      socket.unref();
      let ending = false;
      const end = () => {
        if (ending) return;
        ending = true;
        globalThis.process.exit(1);
      };
      socket.on("error", end);
      socket.on("close", end);
    }
  }

  class Panic extends Error {}

  // Whether the program has a bug, so that nothing else should run.
  let hasPanicked = false;
  // Whether the code of a test runs now, so that a failure of a server request stays out of the
  // standard error output of the test runner.
  let isTesting = false;
  // Whether code of the program runs now, and not only foreign code that it has passed functions to.
  let isRunning = false;
  // The task currently being stepped by a scheduler, or `null` outside of a scheduler.
  let currentTask = null;
  // A request from the operating system to stop the program (PRG-05), and how to stop `main`.
  let stopSignal = null;
  let stopCurrentMain = () => {};
  let removeStopSignals = () => {};

  // Whether `main` has started and has not ended, and what it waits for from foreign code
  // (PRG-05). Node says when nothing is left that could wake the program: `beforeExit`. A browser
  // has no such moment, so a page that waits for a promise that never settles goes on waiting.
  let mainIsOpen = false;
  const foreignWaits = new Set();
  let watchesEnd = false;

  const waitedFor = () => {
    const waits = [...foreignWaits];
    const wait = waits.find((each) => each.isMain) ?? waits[0];
    if (wait === undefined) return "`main` had not ended";
    const who = wait.isMain ? "`main` waited" : "a task of `main` waited";
    return `${who} for the foreign function \`${wait.name}\``;
  };

  const watchEnd = () => {
    mainIsOpen = true;
    const proc = globalThis.process;
    if (watchesEnd || typeof proc?.once !== "function") return;
    watchesEnd = true;
    proc.once("beforeExit", () => {
      if (!mainIsOpen) return;
      hasPanicked = true;
      report({ panic: `the program ended while ${waitedFor()}` });
    });
  };

  const installStopSignals = () => {
    const proc = globalThis.process;
    if (proc === undefined || typeof proc.on !== "function") return;
    const stop = (signal) => {
      if (stopSignal !== null) return;
      stopSignal = signal;
      // A second request ends the program at once.
      removeStopSignals();
      stopCurrentMain();
    };
    const onInterrupt = () => stop("SIGINT");
    const onTerminate = () => stop("SIGTERM");
    removeStopSignals = () => {
      proc.off?.("SIGINT", onInterrupt);
      proc.off?.("SIGTERM", onTerminate);
      removeStopSignals = () => {};
    };
    proc.on("SIGINT", onInterrupt);
    proc.on("SIGTERM", onTerminate);
  };

  const panic = (message) => {
    hasPanicked = true;
    throw new Panic(message);
  };

  // A panic in the code of the program also says where, with the path of the file and the line
  // that the compiler gives (MODE-26). Only the failing path gets here, so the places that the
  // checks below are called with cost nothing otherwise.
  const panicAt = (message, place) => panic(place === undefined ? message : `${message}\n  ${place}`);

  // Checks the result of a calculation. JavaScript has a second zero, `-0`, which becomes `0`.
  const integer = (type, smallest, largest) => (value, place) => {
    if (value < smallest || value > largest) panicAt(`the result does not fit \`${type}\``, place);
    return value === 0 ? 0 : value;
  };

  const checkDivisor = (divisor, place) => {
    if (divisor === 0 || divisor === 0n) panicAt("division by zero", place);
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

  // Marks a `RangeError` as a panic before `finally` runs, so deferred code is skipped (MODE-26).
  const rethrow = (error) => {
    if (error instanceof RangeError) hasPanicked = true;
    throw error;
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

  // A request from a generator to wait for `millis` milliseconds.
  class Wait {
    constructor(millis, scheduler = undefined) {
      this.millis = millis;
      this.scheduler = scheduler;
    }
  }

  // Identifies which scheduler owns an `Async` handler object.
  const schedulerOf = Symbol("scheduler");
  const REAL = {};

  // A request from a generator to wait until `promise` is settled.
  class PromiseWait {
    constructor(promise, cancel = undefined, waitsForFinish = false, foreignName = undefined) {
      this.promise = promise;
      this.cancel = cancel;
      this.waitsForFinish = waitsForFinish;
      // The foreign function that returned the promise, if one did.
      this.foreignName = foreignName;
      this.scheduler = REAL;
    }
  }

  // Marks a function as a generator, or attaches its generator to a plain function.
  const waits = Symbol("waits");
  // Marks a handler of the runtime, which stays while foreign code can call the program (FFI-27).
  const lasting = Symbol("lasting");
  // Leads from a real handler that waits to the one that blocks.
  const blocking = Symbol("blocking");
  const waiting = (fn) => {
    fn[waits] = true;
    return fn;
  };
  const dual = (plain, generator) => {
    plain[waits] = generator;
    return plain;
  };
  const pair = (plain, maybeWaiting) => {
    const marker = maybeWaiting[waits];
    if (marker === undefined) return plain;
    return dual((...values) => plain(...values), marker === true ? maybeWaiting : marker);
  };

  // Calls a function value or handler operation from code that waits.
  function* call(fn, ...values) {
    const marker = fn[waits];
    if (marker === undefined) return fn(...values);
    return yield* (marker === true ? fn : marker)(...values);
  }

  // Binds hidden arguments while keeping the mark on functions that might wait.
  const partial = (fn, ...bound) => {
    const wrapped = (...values) => fn(...bound, ...values);
    const marker = fn[waits];
    if (marker === undefined) return wrapped;
    if (marker === true) return waiting(wrapped);
    return dual(wrapped, (...values) => marker(...bound, ...values));
  };

  const escapes = { "\n": "\\n", "\r": "\\r", "\t": "\\t", '"': '\\"', "\\": "\\\\", "${": "\\${" };

  // Text as it is written in Asterion.
  const quote = (text) => {
    const escape = (found) => escapes[found] ?? `\\u{${found.codePointAt(0).toString(16)}}`;
    return `"${text.replace(/["\\]|\$\{|\p{Cc}/gu, escape)}"`;
  };

  const FULL_STACK = "the program ran out of stack";

  // The message of a panic that an error stands for, or `undefined` if it is not from the program.
  // A `RangeError` is a full stack, a text that is too long, or an array that is too large.
  const panicText = (error) => {
    if (error instanceof Panic) return error.message;
    if (!(error instanceof RangeError)) return undefined;
    // A text that grows too long piece by piece is refused by the engine. The words differ
    // between engines.
    if (/string length|allocation size|Out of memory/i.test(error.message)) {
      return "the text is too long";
    }
    if (/array length/i.test(error.message)) return "the array is too large";
    return FULL_STACK;
  };

  // The places of the calls in the code of the program, which a panic lists (MODE-42): the files,
  // the functions, each with the number of its file, and the calls as text, which only a panic
  // reads (`marks.rs`). `firstLine` is the line of this module where the code starts.
  let calls = { firstLine: 0, files: [], functions: [], marks: "" };
  const setCalls = (firstLine, files, functions, marks) => {
    calls = { firstLine, files, functions, marks };
    // A full stack is an error of the JavaScript engine, which keeps as many calls as this says.
    Error.stackTraceLimit = Infinity;
  };

  // The place of each call, by its line and column in this module.
  const callPlaces = () => {
    const digits = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const places = new Map();
    let at = 0;
    const next = () => {
      let [number, scale, digit] = [0, 1, 0];
      do {
        digit = digits.indexOf(calls.marks[at++]);
        number += (digit & 31) * scale;
        scale *= 32;
      } while (digit > 31);
      return number % 2 === 1 ? -(number - 1) / 2 : number / 2;
    };
    let [line, column, place] = [calls.firstLine, 0, 0];
    while (at < calls.marks.length) {
      const lines = next();
      line += lines;
      column = (lines === 0 ? column : 0) + next();
      const name = 2 * next();
      place += next();
      const file = calls.files[calls.functions[name + 1]];
      places.set(`${line}:${column}`, { at: `  ${file}:${place}`, name: calls.functions[name] });
    }
    return places;
  };

  // The calls that had not ended when an error was made, the innermost first, up to the function
  // of the task that made it. Only V8 says where each one is; elsewhere there are none.
  const callsOf = (error) => {
    const before = Error.prepareStackTrace;
    Error.prepareStackTrace = (_, sites) => sites;
    const sites = error.stack;
    Error.prepareStackTrace = before;
    if (!Array.isArray(sites)) return [];
    const end = sites.findIndex((site) => site.getFunctionName() === "stepTask");
    const own = end < 0 ? sites : sites.slice(0, end);
    return own.map((site) => `${site.getLineNumber()}:${site.getColumnNumber()}`);
  };

  // Adds the calls around the one that waits for a task, such as `async.scope`, to a panic of the
  // task that goes on from there.
  const passOn = (error) => {
    if (error instanceof Panic || error instanceof RangeError) {
      error.calls = [...(error.calls ?? callsOf(error)), ...callsOf(new Error())];
    }
    return error;
  };

  // The lines for calls. Rounds of up to 8 calls that repeat are there once, with a count, and the
  // middle of a list that is still long is left out. The native target does the same
  // (`listing.rs`), so that both print the same text. The number of the calls of a full stack says
  // only how large the stack is, so it is `many`.
  const listing = (found, isFull) => {
    const number = (count) => (isFull ? "many" : count);
    const lines = [];
    let round;
    const endRound = () => {
      if (round !== undefined) lines.push(...round.calls.slice(0, round.begun));
      round = undefined;
    };
    for (const call of found) {
      if (round !== undefined && round.calls[round.begun] === call) {
        round.begun += 1;
        if (round.begun === round.calls.length) {
          round.begun = 0;
          round.times += 1;
        }
        continue;
      }
      endRound();
      lines.push(call);
      for (let count = 1; count <= 8 && 3 * count <= lines.length; count++) {
        const last = lines.slice(-count);
        const isRound = last.every(
          (line, index) =>
            typeof line !== "object" &&
            line === lines.at(index - 2 * count) &&
            line === lines.at(index - 3 * count),
        );
        if (!isRound) continue;
        lines.length -= 2 * count;
        round = { calls: last, times: 2, begun: 0 };
        lines.push(round);
        break;
      }
    }
    endRound();
    const text = (line) => {
      if (typeof line !== "object") return `\n${line}`;
      const { calls: same, times } = line;
      const what = same.length === 1 ? "the same call" : `the same ${same.length} calls`;
      return `\n  ... ${what} ${number(times)} more times`;
    };
    if (lines.length <= 60) return lines.map(text).join("");
    const middle = lines.slice(40, -20);
    const count = (total, line) =>
      total + (typeof line === "object" ? line.calls.length * line.times : 1);
    const left = middle.reduce(count, 0);
    const more = `\n  ... ${left === 1 ? "1 more call" : `${number(left)} more calls`}`;
    return lines.slice(0, 40).map(text).join("") + more + lines.slice(-20).map(text).join("");
  };

  // The message of a panic, and then the calls that had not ended (MODE-42). A line of the message
  // with nothing but the place of the first call is left out, because the line of that call says it
  // as well. `undefined` for an error that is not a panic.
  const panicWithCalls = (error) => {
    const message = panicText(error);
    if (message === undefined) return undefined;
    const places = callPlaces();
    const known = (error.calls ?? callsOf(error)).map((call) => places.get(call));
    const found = known.filter((place) => place !== undefined);
    const lines = message.split("\n").filter((line) => line !== found[0]?.at);
    const all = found.map(({ at, name }) => `${at} in ${name}`);
    return lines.join("\n") + listing(all, message === FULL_STACK);
  };

  // A value in a message.
  const show = (value) => {
    if (value === undefined) return "()";
    if (typeof value === "string") return quote(value);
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

  // Runs `main` or a test, and gives it a handler for failures. Returns the failure or the message
  // of the panic that ended it, or nothing if it came to its end.
  const problem = (run) => {
    hasPanicked = false;
    isRunning = true;
    const fail = (stop) => [{ raise: (error) => stop({ error }) }];
    try {
      return handle(fail, (handler) => {
        run(handler);
      });
    } catch (error) {
      const message = panicWithCalls(error);
      if (message === undefined) {
        printRest();
        throw error;
      }
      hasPanicked = true;
      return { panic: message };
    } finally {
      isRunning = false;
    }
  };

  // Lets Node write everything before it ends. A browser has no exit codes.
  const setExitCode = (code) => {
    if (globalThis.process !== undefined) process.exitCode = code;
  };

  // The exit code that a value of `ExitCode` stands for, or zero for `Unit`.
  const exitCodeOf = (value) => (typeof value === "number" ? value : 0);

  // Finishes `main` with the output and exit code required by PRG-05.
  const report = (found, code = 0) => {
    mainIsOpen = false;
    foreignWaits.clear();
    removeStopSignals();
    stopCurrentMain = () => {};
    closeAll();
    printRest();
    if (found === undefined) {
      if (stopSignal !== null) {
        const signal = stopSignal;
        stopSignal = null;
        globalThis.process.kill(globalThis.process.pid, signal);
      } else {
        setExitCode(code);
      }
      return;
    }
    stopSignal = null;
    if ("panic" in found) {
      console.error(`panic: ${found.panic}`);
      setExitCode(101);
    } else {
      console.error(`error: ${found.error}`);
      setExitCode(1);
    }
  };

  // Turns a caught failure or panic into a value for `report`, or `undefined` to rethrow.
  const catchOutcome = (error, owner) => {
    if (error instanceof Stop && error.owner === owner) return error.value;
    const message = panicWithCalls(error);
    if (message !== undefined) {
      hasPanicked = true;
      return { panic: message };
    }
    return undefined;
  };

  // Stops a wait of `main` that a panic in foreign code has ended.
  let cancelWait = () => {};

  // What happens with a panic in a function that foreign code calls later, or with a failure that
  // reaches the handler of `main` there (FFI-27). A test run replaces it.
  let reportLate = (found) => {
    cancelWait();
    report(found);
  };

  // The answers of an operation that can fail (EFF-44).
  const ok = (value) => ({ tag: "Ok", _0: value });
  const failed = (tag, ...values) => {
    const fields = values.map((value, position) => [`_${position}`, value]);
    return { tag: "Err", _0: { tag, ...Object.fromEntries(fields) } };
  };

  // Bytes from the secure source of the system, which gives at most 65536 at once.
  const randomBytes = (count) => {
    const bytes = [];
    while (bytes.length < count) {
      const part = new Uint8Array(Math.min(count - bytes.length, 65536));
      bytes.push(...crypto.getRandomValues(part));
    }
    return bytes;
  };

  // The standard output. Only Node can write text without a line end, so elsewhere such text
  // waits for the next line end, or for the end of the program.
  const output = { waiting: "" };
  const print = (text) => {
    if (globalThis.process?.stdout === undefined) output.waiting += text;
    else process.stdout.write(text);
  };
  const printLine = (text) => {
    console.log(output.waiting + text);
    output.waiting = "";
  };
  const printRest = () => {
    if (output.waiting !== "") printLine("");
  };

  // What the parts below close when the program ends, such as open files and connections, and
  // what they stop when a task is cancelled.
  const closers = [];
  const taskClosers = [];
  const closeAll = () => {
    for (const close of closers) close();
  };

  // The number for the next open file, stream, or connection: one more than the last one, and after
  // the largest `i32` again from 1, without those in `open`.
  const newNumber = (last, open) => {
    let number = last;
    do number = number === 2147483647 ? 1 : number + 1;
    while (open.has(number));
    return number;
  };

  // The handlers for the effects of the system, and those that wait for promises instead of
  // blocking. A browser has no arguments and no environment.
  const system = {};
  const systemWaiting = {};
  Object.assign(system, {
    // An `i64` is a BigInt.
    Clock: { now: () => BigInt(Date.now()) },
    Random: { bytes: randomBytes },
    Env: {
      args: () => (globalThis.process?.argv ?? []).slice(2),
      var: (name) => {
        const value = globalThis.process?.env[name];
        return value === undefined ? failed("Missing", name) : ok(value);
      },
    },
    IO: {},
  });

  // The names of `$`.
  const exported = {};
  Object.assign(exported, {
    calls: setCalls,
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
    quote,
    handle,
    cleanUp,
    rethrow,
    waiting,
    dual,
    pair,
    partial,

    // `break`, `continue`, and `return` out of a function that only JavaScript needs.
    leave: (end, value) => {
      end.value = value;
      throw end;
    },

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
    divide: (left, right, place) => {
      checkDivisor(right, place);
      return (left - (left % right)) / right;
    },
    remainder: (left, right, place) => {
      checkDivisor(right, place);
      return left % right;
    },

    system,
    systemWaiting,

    // Runs `main`, and gives it a handler for each kind of failure, which needs a function that
    // writes the failure as text.
    // `values` calculates the values outside of functions (PRG-04).
    start: (main, values) => {
      let code = 0;
      const found = problem((handler) => {
        values();
        const result = main((text) => ({
          raise: (error) => handler.raise(text(error)),
          format: (error) => text(error),
          [lasting]: true,
        }));
        code = exitCodeOf(result);
      });
      report(found, code);
    },
  });

  // part: generators needs: core
  const OP_SCOPE = 0;
  const OP_SPAWN = 1;
  const OP_WAIT = 2;
  const OP_CHECK = 3;
  const OP_TIMEOUT = 4;
  const OP_CANCEL = 5;
  const OP_LOCK = 6;
  // Waits as `data(task)` says: it gives `{ value }` to go on at once, or `null` after it has
  // noted the task where something will wake it.
  const OP_PARK = 7;

  // A request from a task generator to its scheduler.
  class TaskOp {
    constructor(kind, scheduler, data) {
      this.kind = kind;
      this.scheduler = scheduler;
      this.data = data;
    }
  }
  const CANCEL_CHECK = new TaskOp(OP_CANCEL, undefined, undefined);

  // Wraps the value passed to `resume` inside `handleWaiting`, apart from `Wait` requests.
  class Resume {
    constructor(value) {
      this.value = value;
    }
  }

  // Runs a generator that handles `Async` inside code without `Async`.
  const drain = (generator) => {
    const step = generator.next();
    if (!step.done) {
      if (step.value instanceof TaskOp) {
        panic("tasks cannot run under a handler for `Async` alone");
      }
      panic("code waited without a handler for `Async`");
    }
    return step.value;
  };

  // Finishes a stopped generator when its `finally` block itself waits.
  function* finishClosed(running, first) {
    let step = first;
    while (!step.done) {
      let value;
      let throwing = false;
      try {
        value = yield step.value;
      } catch (error) {
        value = error;
        throwing = true;
      }
      step = throwing ? running.throw(value) : running.next(value);
    }
  }

  // Steps a paused clause generator, forwarding `Wait` requests until it ends or hits `Resume`.
  function* drive(running, input, isThrow, stopOnResume) {
    let value = input;
    let throwing = isThrow;
    let kept = false;
    try {
      while (true) {
        const step = throwing ? running.throw(value) : running.next(value);
        if (step.done) {
          kept = true;
          return { done: true, value: step.value };
        }
        if (stopOnResume && step.value instanceof Resume) {
          kept = true;
          return { done: false, value: step.value.value };
        }
        try {
          value = yield step.value;
          throwing = false;
        } catch (error) {
          value = error;
          throwing = true;
        }
      }
    } catch (error) {
      rethrow(error);
    } finally {
      if (!kept && !hasPanicked) {
        const closed = running.return();
        if (!closed.done) yield* finishClosed(running, closed);
      }
    }
  }

  // Like `handle`, when the handled code, a clause, or `finish` can wait.
  function* handleWaiting(handlers, run, finish = (value) => value) {
    const owner = {};
    const waitingClauses = [];
    const stop = (value) => {
      throw new Stop(owner, value);
    };
    const pause = (clause) => {
      if (clause[waits] === undefined) {
        return (...values) => {
          const running = clause(...values);
          const { value, done } = running.next();
          if (done) stop(value);
          waitingClauses.push(running);
          return value.value;
        };
      }
      return waiting(function* (...values) {
        const running = clause(...values);
        const step = yield* drive(running, undefined, false, true);
        if (step.done) stop(step.value);
        waitingClauses.push(running);
        return step.value;
      });
    };
    function* start() {
      let value;
      try {
        value = yield* call(run, ...handlers(stop, pause));
      } catch (error) {
        if (error instanceof Stop && error.owner === owner) return error.value;
        throw error;
      }
      return yield* call(finish, value);
    }
    let next = () => start();
    try {
      while (true) {
        let result;
        let stopped;
        let isStopped = false;
        try {
          result = yield* next();
        } catch (error) {
          stopped = error;
          isStopped = true;
        }
        const clause = waitingClauses.pop();
        if (clause === undefined) {
          if (isStopped) throw stopped;
          return result;
        }
        next = function* () {
          return (yield* drive(clause, isStopped ? stopped : result, isStopped, false)).value;
        };
      }
    } catch (error) {
      rethrow(error);
    } finally {
      while (waitingClauses.length > 0 && !hasPanicked) {
        const clause = waitingClauses.pop();
        const closed = clause.return();
        if (!closed.done) yield* finishClosed(clause, closed);
      }
    }
  }

  // Like `cleanUp`, when any deferred expression can wait. Keeps `deferDepth` on the current task
  // so cancellation waits for pending `defer` expressions to finish (EFF-36, EXP-36).
  function* cleanUpWaiting(deferred) {
    const task = currentTask;
    if (task !== null) task.deferDepth += 1;
    try {
      while (deferred.length > 0 && !hasPanicked) {
        try {
          yield* call(deferred.pop());
        } catch (error) {
          if (error instanceof Stop) panic("a handler stopped the code of a `defer`");
          throw error;
        }
      }
    } finally {
      if (task !== null) task.deferDepth -= 1;
    }
    if (task !== null && task.cancelRequested && !task.unwinding && task.deferDepth === 0) {
      yield CANCEL_CHECK;
    }
  }

  Object.assign(exported, {
    handleWaiting,
    cleanUpWaiting,
    call,
    drain,
    resume: (value) => new Resume(value),
    attemptWaiting: (run) =>
      handleWaiting(
        (stop) => [{ raise: (error) => stop({ tag: "Err", _0: error }) }],
        waiting(run),
        (value) => ({ tag: "Ok", _0: value }),
      ),
  });

  // part: numbers needs: core
  // The range and width of each type for whole numbers, and whether JavaScript keeps it as a BigInt.
  const integers = {
    i8: { smallest: -128n, largest: 127n, bits: 8 },
    i16: { smallest: -32768n, largest: 32767n, bits: 16 },
    i32: { smallest: -2147483648n, largest: 2147483647n, bits: 32 },
    i64: {
      smallest: -9223372036854775808n,
      largest: 9223372036854775807n,
      bits: 64,
      big: true,
    },
    u8: { smallest: 0n, largest: 255n, bits: 8 },
    u16: { smallest: 0n, largest: 65535n, bits: 16 },
    u32: { smallest: 0n, largest: 4294967295n, bits: 32 },
    u64: { smallest: 0n, largest: 18446744073709551615n, bits: 64, big: true },
    usize: { smallest: 0n, largest: BigInt(Number.MAX_SAFE_INTEGER), bits: 53 },
  };

  const asBigInt = (value) => (typeof value === "bigint" ? value : BigInt(value));

  const fromBigInt = (type, value) => (integers[type].big ? value : Number(value));

  const within = (type, value) => {
    const { smallest, largest } = integers[type];
    return value >= smallest && value <= largest;
  };

  // Keeps a value within its type by going around at the ends (TYP-43).
  const wrap = (type, value) => {
    const { largest, bits } = integers[type];
    const modulus = 1n << BigInt(bits);
    let result = value % modulus;
    if (result < 0n) result += modulus;
    if (result > largest) result -= modulus;
    return fromBigInt(type, result);
  };

  const wrappingOf = (type) => ({
    [`wrapping_add_${type}`]: (value, other) => wrap(type, asBigInt(value) + asBigInt(other)),
    [`wrapping_sub_${type}`]: (value, other) => wrap(type, asBigInt(value) - asBigInt(other)),
    [`wrapping_mul_${type}`]: (value, other) => wrap(type, asBigInt(value) * asBigInt(other)),
  });

  // The integerOperations on the bits of a whole number (TYP-48).
  const bitsOf = (type) => {
    const { bits } = integers[type];
    const article = type.startsWith("i") ? "an" : "a";
    const checked = (count) => {
      if (count >= bits) panic(`cannot shift ${article} \`${type}\` by ${count} bits`);
      return BigInt(count);
    };
    return {
      [`bit_and_${type}`]: (value, other) => fromBigInt(type, asBigInt(value) & asBigInt(other)),
      [`bit_or_${type}`]: (value, other) => fromBigInt(type, asBigInt(value) | asBigInt(other)),
      [`bit_xor_${type}`]: (value, other) => fromBigInt(type, asBigInt(value) ^ asBigInt(other)),
      [`shift_left_${type}`]: (value, count) => wrap(type, asBigInt(value) << checked(count)),
      [`shift_right_${type}`]: (value, count) =>
        fromBigInt(type, asBigInt(value) >> checked(count)),
    };
  };

  // Finds out whether the number in a text fits a type, and reads it.
  const reading = (type) => {
    const { smallest, largest, big } = integers[type];
    return {
      [`fits_${type}`]: (text) => {
        const value = BigInt(text);
        return value >= smallest && value <= largest;
      },
      [`read_${type}`]: (text) => {
        const value = BigInt(text);
        return big ? value : Number(value);
      },
    };
  };

  // Rounds a whole number that JavaScript keeps as a BigInt to `f32` directly, without `f64`.
  const bigToF32 = (value) => {
    if (value === 0n) return 0;
    const negative = value < 0n;
    let bits = negative ? -value : value;
    const length = bits.toString(2).length;
    if (length > 24) {
      const shift = BigInt(length - 24);
      let top = bits >> shift;
      const rest = bits & ((1n << shift) - 1n);
      const half = 1n << (shift - 1n);
      if (rest > half || (rest === half && (top & 1n) === 1n)) top += 1n;
      bits = top << shift;
    }
    const result = Number(bits);
    return negative ? -result : result;
  };

  const wholeToWhole = (from, to) => ({
    [`convert_${from}_to_${to}`]: (value) => fromBigInt(to, asBigInt(value)),
    [`try_convert_${from}_to_${to}`]: (value) => {
      const number = asBigInt(value);
      if (!within(to, number)) return { tag: "None" };
      return { tag: "Some", _0: fromBigInt(to, number) };
    },
  });

  const wholeToFloat = (from, to) => ({
    [`convert_${from}_to_${to}`]: (value) => {
      if (to === "f64") return Number(value);
      return typeof value === "bigint" ? bigToF32(value) : Math.fround(value);
    },
  });

  const floatToWhole = (from, to) => ({
    [`try_convert_${from}_to_${to}`]: (value) => {
      if (!Number.isFinite(value)) return { tag: "None" };
      const number = BigInt(Math.trunc(value));
      if (!within(to, number)) return { tag: "None" };
      return { tag: "Some", _0: fromBigInt(to, number) };
    },
  });

  const conversions = { convert_f32_to_f64: (value) => value, convert_f64_to_f32: Math.fround };
  for (const from of Object.keys(integers)) {
    for (const to of Object.keys(integers)) {
      if (from !== to) Object.assign(conversions, wholeToWhole(from, to));
    }
    Object.assign(conversions, wholeToFloat(from, "f32"));
    Object.assign(conversions, wholeToFloat(from, "f64"));
  }
  for (const to of Object.keys(integers)) {
    Object.assign(conversions, floatToWhole("f32", to));
    Object.assign(conversions, floatToWhole("f64", to));
  }

  // The functions of floating-point numbers (TYP-47).
  const floatOperations = {
    sqrt: Math.sqrt,
    pow: Math.pow,
    abs: Math.abs,
    floor: Math.floor,
    ceil: Math.ceil,
    trunc: Math.trunc,
    round: (value) => Math.sign(value) * Math.round(Math.abs(value)),
    sin: Math.sin,
    cos: Math.cos,
    tan: Math.tan,
    exp: Math.exp,
    ln: Math.log,
  };

  const floatsOf = (type) => {
    const functions = {
      [`is_nan_${type}`]: (value) => Number.isNaN(value),
      [`is_finite_${type}`]: (value) => Number.isFinite(value),
    };
    const round = type === "f32" ? Math.fround : (value) => value;
    for (const [name, operation] of Object.entries(floatOperations)) {
      functions[`${name}_${type}`] = (...values) => round(operation(...values));
    }
    return functions;
  };

  const floats = {};
  for (const type of ["f32", "f64"]) {
    Object.assign(floats, floatsOf(type));
  }

  const integerOperations = {};
  for (const type of Object.keys(integers)) {
    Object.assign(integerOperations, wrappingOf(type), bitsOf(type));
  }

  const readings = {};
  for (const type of Object.keys(integers)) {
    Object.assign(readings, reading(type));
  }
  Object.assign(exported, {
    ...readings,
    ...conversions,
    ...floats,
    ...integerOperations,
  });

  // part: decimals needs: core
  // The same for two floating-point numbers. `NaN` equals itself and is greater than all others.
  const compareFloats = (left, right) => {
    if (left < right) return -1;
    if (left > right) return 1;
    return Number(Number.isNaN(left)) - Number(Number.isNaN(right));
  };

  // The shortest text that gives the same number, as it is written in Asterion.
  const floatText = (value) => {
    if (!Number.isFinite(value)) return String(value);
    const text = Object.is(value, -0) ? "-0" : String(value).replace("e+", "e");
    return /[.e]/.test(text) ? text : `${text}.0`;
  };

  // JavaScript would write all digits of the `f64` with the same value.
  const shortText = (value) => {
    if (!Number.isFinite(value)) return floatText(value);
    let digits = 1;
    while (Math.fround(Number(value.toPrecision(digits))) !== value) digits += 1;
    return floatText(Number(value.toPrecision(digits)));
  };

  // The bits of an `f32`, and the `f32` value of bits.
  const f32Bits = (value) => {
    const view = new DataView(new ArrayBuffer(4));
    view.setFloat32(0, value, false);
    return view.getUint32(0, false);
  };

  const f32FromBits = (bits) => {
    const view = new DataView(new ArrayBuffer(4));
    view.setUint32(0, bits, false);
    return view.getFloat32(0, false);
  };

  // The exact value of an `f64` as a whole number times a power of two.
  const decomposeDouble = (value) => {
    const view = new DataView(new ArrayBuffer(8));
    view.setFloat64(0, value, false);
    const high = view.getUint32(0, false);
    const low = view.getUint32(4, false);
    const negative = (high & 0x80000000) !== 0;
    const exponent = (high & 0x7ff00000) >>> 20;
    let mantissa = BigInt(high & 0xfffff) * 0x100000000n + BigInt(low);
    if (exponent === 0) return { negative, mantissa, exponent2: -1074 };
    mantissa += 1n << 52n;
    return { negative, mantissa, exponent2: exponent - 1075 };
  };

  // The exact value of decimal text as its sign, digits, and power of ten.
  const exactDecimal = (text) => {
    let rest = text;
    let negative = false;
    if (rest.startsWith("-")) {
      negative = true;
      rest = rest.slice(1);
    }
    let exponent = 0;
    const marker = rest.search(/[eE]/);
    if (marker !== -1) {
      exponent = Number(rest.slice(marker + 1));
      rest = rest.slice(0, marker);
    }
    const dot = rest.indexOf(".");
    if (dot !== -1) {
      exponent -= rest.length - dot - 1;
      rest = rest.slice(0, dot) + rest.slice(dot + 1);
    }
    const digits = rest.replace(/^0+/, "") || "0";
    return { negative, digits, exponent };
  };

  // Says with a negative number, zero, or a positive number how decimal text is ordered with an
  // exact `f64` value.
  const compareDecimal = (text, value) => {
    const { negative, digits, exponent } = exactDecimal(text);
    const target = decomposeDouble(value);
    if (digits === "0") {
      if (target.mantissa === 0n) return 0;
      return target.negative ? 1 : -1;
    }
    if (negative !== target.negative) return negative ? -1 : 1;
    let left = BigInt(digits);
    let right = target.mantissa;
    if (exponent >= 0) left *= 10n ** BigInt(exponent);
    else right *= 10n ** BigInt(-exponent);
    if (target.exponent2 >= 0) right *= 1n << BigInt(target.exponent2);
    else left *= 1n << BigInt(-target.exponent2);
    const magnitude = left < right ? -1 : left > right ? 1 : 0;
    return negative ? -magnitude : magnitude;
  };

  // Rounds decimal text to the nearest `f32`, without rounding through `f64` (TYP-53). Only text
  // whose `f64` value is exactly between two `f32` values can round the wrong way.
  const readF32 = (text) => {
    const number = Number(text);
    const rounded = Math.fround(number);
    if (!Number.isFinite(number) || number === rounded) return rounded;
    const bits = f32Bits(rounded);
    const signBit = rounded < 0 || Object.is(rounded, -0);
    const higher = number > rounded;
    const delta = higher !== signBit ? 1 : -1;
    const neighbor = f32FromBits((bits + delta) >>> 0);
    let midpoint;
    if (Number.isFinite(rounded) && Number.isFinite(neighbor)) {
      midpoint = (rounded + neighbor) / 2;
    } else {
      const finite = Number.isFinite(rounded) ? rounded : neighbor;
      const inward = f32FromBits((f32Bits(finite) - 1) >>> 0);
      midpoint = finite + (finite - inward) / 2;
    }
    if (number !== midpoint) return rounded;
    const side = compareDecimal(text, number);
    if (side === 0) return rounded;
    if (side > 0) return higher ? neighbor : rounded;
    return higher ? rounded : neighbor;
  };

  Object.assign(exported, {
    is_whole_number: (text) => /^-?[0-9]+$/.test(text),
    is_decimal_number: (text) => /^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/.test(text),
    read_f64: (text) => Number(text),
    read_f32: readF32,
    compareFloats,
    f32_text: shortText,
    f64_text: floatText,
  });

  // part: text needs: core
  // Says with a negative number, zero, or a positive number how two texts are ordered. JavaScript
  // has two halves for characters above U+FFFF, which are smaller than U+E000 to U+FFFF.
  const compareText = (left, right) => {
    const rank = (half) => (half >= 0xe000 ? half - 0x800 : half >= 0xd800 ? half + 0x2000 : half);
    const length = Math.min(left.length, right.length);
    for (let index = 0; index < length; index += 1) {
      const [first, second] = [left.charCodeAt(index), right.charCodeAt(index)];
      if (first !== second) return rank(first) - rank(second);
    }
    return left.length - right.length;
  };

  // The most units that a text can have is the limit of the engine, which refuses a longer one with
  // a `RangeError` that `panicText` turns into the panic of the program.

  // Runs `make` and gives back `Some` with its text, or `None` if the engine refuses the length.
  const checkedText = (make) => {
    try {
      return { tag: "Some", _0: make() };
    } catch (error) {
      if (error instanceof RangeError) return { tag: "None" };
      throw error;
    }
  };

  // The position in `text` after `count` characters, starting at `from`. A character above U+FFFF
  // takes two units.
  const textPosition = (text, from, count) => {
    let position = from;
    let left = count;
    while (position < text.length && left > 0) {
      const code = text.charCodeAt(position);
      position += code >= 0xd800 && code <= 0xdbff ? 2 : 1;
      left -= 1;
    }
    return position;
  };

  // How many characters `text` has. A character above U+FFFF takes two units.
  const textCount = (text) => {
    let position = 0;
    let count = 0;
    while (position < text.length) {
      const code = text.charCodeAt(position);
      position += code >= 0xd800 && code <= 0xdbff ? 2 : 1;
      count += 1;
    }
    return count;
  };

  Object.assign(exported, {
    quote_character: (value) => `'${value === '"' ? value : value === "'" ? "\\'" : quote(value).slice(1, -1)}'`,
    char_code: (character) => character.codePointAt(0),
    char_from_code: (code) =>
      code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)
        ? { tag: "None" }
        : { tag: "Some", _0: String.fromCodePoint(code) },
    byte_length: (text) => new TextEncoder().encode(text).length,
    text_chars: (text) => Array.from(text),
    text_from_chars: (characters) => characters.join(""),
    text_bytes: (text) => Array.from(new TextEncoder().encode(text)),
    text_from_bytes: (bytes) => {
      try {
        const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
        return { tag: "Some", _0: text.decode(Uint8Array.from(bytes)) };
      } catch {
        return { tag: "None" };
      }
    },
    // Text is well-formed UTF-16 here, so a part is found only at whole characters.
    text_contains: (text, part) => text.includes(part),
    text_starts_with: (text, start) => text.startsWith(start),
    text_ends_with: (text, end) => text.endsWith(end),
    text_split: (text, separator) => text.split(separator),
    text_split_first: (text, separator) => {
      const at = text.indexOf(separator);
      return at < 0 ? [text] : [text.slice(0, at), text.slice(at + separator.length)];
    },
    text_lines: (text) => {
      const pieces = text.split("\n");
      const last = pieces.pop();
      const lines = pieces.map((line) => (line.endsWith("\r") ? line.slice(0, -1) : line));
      if (last !== "") lines.push(last);
      return lines;
    },
    // `trimStart` and `trimEnd` of JavaScript remove more kinds of space.
    text_trim_start: (text) => {
      let start = 0;
      while (start < text.length && " \t\n\r".includes(text[start])) start += 1;
      return text.slice(start);
    },
    text_trim_end: (text) => {
      let end = text.length;
      while (end > 0 && " \t\n\r".includes(text[end - 1])) end -= 1;
      return text.slice(0, end);
    },
    // A function, because `$&` in a text would stand for what was found.
    text_replace: (text, part, replacement) => text.replaceAll(part, () => replacement),
    text_replace_checked: (text, part, replacement) =>
      checkedText(() => text.replaceAll(part, () => replacement)),
    text_join: (separator, parts) => parts.join(separator),
    text_repeat: (text, count) => text.repeat(count),
    text_repeat_checked: (text, count) => checkedText(() => text.repeat(count)),
    text_reverse: (text) => Array.from(text).reverse().join(""),
    text_to_upper: (text) => text.toUpperCase(),
    text_to_lower: (text) => text.toLowerCase(),
    text_char_count: (text) => textCount(text),
    text_take: (text, count) => text.slice(0, textPosition(text, 0, count)),
    text_skip: (text, count) => text.slice(textPosition(text, 0, count)),
    text_pad_start: (text, count, fill) => {
      const length = textCount(text);
      if (length >= count) return text;
      return fill.repeat(count - length) + text;
    },
    text_pad_start_checked: (text, count, fill) =>
      checkedText(() => {
        const length = textCount(text);
        if (length >= count) return text;
        return fill.repeat(count - length) + text;
      }),
    text_pad_end: (text, count, fill) => {
      const length = textCount(text);
      if (length >= count) return text;
      return text + fill.repeat(count - length);
    },
    text_pad_end_checked: (text, count, fill) =>
      checkedText(() => {
        const length = textCount(text);
        if (length >= count) return text;
        return text + fill.repeat(count - length);
      }),
    text_without_start: (text, start) => text.slice(start.length),
    text_without_end: (text, end) => text.slice(0, text.length - end.length),
    compareText,
  });

  // part: json needs: core, decimals
  // The escapes of a string of JSON, as `std/json` writes it.
  const jsonEscaped = (text) =>
    text.replace(/["\\\u0000-\u001f]/g, (character) => {
      const named = { '"': '\\"', "\\": "\\\\", "\n": "\\n", "\r": "\\r", "\t": "\\t" }[character];
      return named ?? `\\u00${character.charCodeAt(0).toString(16).padStart(2, "0")}`;
    });

  // A value of `Json` as text without spaces, as `to_text` of `std/json` says.
  const jsonText = (json) => {
    const parts = [];
    const write = (value) => {
      switch (value.tag) {
        case "Null":
          parts.push("null");
          break;
        case "Boolean":
          parts.push(value._0 ? "true" : "false");
          break;
        case "Number": {
          const number = value._0;
          if (!Number.isFinite(number)) parts.push("null");
          else if (Object.is(number, -0)) parts.push("-0");
          else if (Number.isInteger(number) && Math.abs(number) < 1e15) parts.push(String(number));
          else parts.push(floatText(number));
          break;
        }
        case "Text":
          parts.push(`"${jsonEscaped(value._0)}"`);
          break;
        case "List":
          parts.push("[");
          value._0.forEach((item, position) => {
            if (position > 0) parts.push(",");
            write(item);
          });
          parts.push("]");
          break;
        default:
          parts.push("{");
          value._0.forEach(([name, item], position) => {
            if (position > 0) parts.push(",");
            parts.push(`"${jsonEscaped(name)}":`);
            write(item);
          });
          parts.push("}");
      }
    };
    write(json);
    return parts.join("");
  };

  Object.assign(exported, {
    text_json_escaped: jsonEscaped,
    json_text: jsonText,
  });

  // part: regex needs: core
  // Regular expressions (PRG-51). On JavaScript only the part whose meaning is the same as the
  // crate `regex` works: a pattern between `^` and `$`, with characters, exact classes, dot,
  // groups and at most one of `*`, `+`, and `?`, and no escapes, `|`, or `{}`. Any other pattern
  // says that only the native target has it.
  const regexBrowser = (pattern) => {
    const chars = Array.from(pattern);
    if (chars[0] !== "^" || chars[chars.length - 1] !== "$") return null;
    let at = 1;
    let repeats = 0;
    const names = [];
    const isRangeChar = (character) => /^[A-Za-z0-9]$/.test(character);
    const parseClass = () => {
      at += 1;
      let body = "";
      while (at < chars.length) {
        const character = chars[at];
        if (character === "]") {
          if (body === "") return null;
          at += 1;
          return `[${body}]`;
        }
        if (character === "[" || character === "\\" || character === "^") return null;
        if (isRangeChar(character)) {
          const end = chars[at + 2];
          if (chars[at + 1] === "-" && end !== undefined) {
            if (!isRangeChar(end) || character.charCodeAt(0) > end.charCodeAt(0)) return null;
            body += `${character}-${end}`;
            at += 3;
          } else {
            body += character;
            at += 1;
          }
        } else if (character === "_" || character === " " || character === "," || character === ":") {
          body += character;
          at += 1;
        } else {
          return null;
        }
      }
      return null;
    };
    const parseGroup = () => {
      at += 1;
      let name = null;
      let capturing = true;
      if (chars[at] === "?") {
        at += 1;
        if (chars[at] === ":") {
          capturing = false;
          at += 1;
        } else if (chars[at] === "<") {
          at += 1;
          let word = "";
          while (at < chars.length && chars[at] !== ">") {
            word += chars[at];
            at += 1;
          }
          if (chars[at] !== ">" || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(word)) return null;
          at += 1;
          name = word;
        } else {
          return null;
        }
      }
      if (capturing) names.push(name ?? "");
      const inner = parseSequence(true);
      if (inner === null) return null;
      const open = name === null ? (capturing ? "(" : "(?:") : `(?<${name}>`;
      return { text: `${open}${inner})`, group: true };
    };
    const parseAtom = () => {
      const character = chars[at];
      if (character === "(") return parseGroup();
      if (character === "[") {
        const found = parseClass();
        return found === null ? null : { text: found, group: false };
      }
      if (character === ".") {
        at += 1;
        return { text: "[^\\n]", group: false };
      }
      if ("\\|{}]*+?^$)".includes(character) || character === undefined) return null;
      at += 1;
      return { text: character, group: false };
    };
    const parseSequence = (inside) => {
      let text = "";
      while (at < chars.length) {
        const character = chars[at];
        if (character === ")") {
          if (!inside) return null;
          at += 1;
          return text;
        }
        if (character === "$") break;
        if (character === "^") return null;
        const atom = parseAtom();
        if (atom === null) return null;
        let piece = atom.text;
        const next = chars[at];
        if (next === "*" || next === "+" || next === "?") {
          if (atom.group || repeats > 0) return null;
          repeats += 1;
          at += 1;
          piece += next;
          if ("*+?".includes(chars[at] ?? "")) return null;
        }
        text += piece;
      }
      return inside ? null : text;
    };
    const body = parseSequence(false);
    if (body === null || at !== chars.length - 1 || chars[at] !== "$") return null;
    try {
      const source = `^${body}(?![\\s\\S])`;
      new RegExp(source, "u");
      return { source, names };
    } catch {
      return null;
    }
  };
  const regexNotHere = "this pattern needs a part that only the native target has";
  const regexValid = (pattern) => {
    const built = regexBrowser(pattern);
    if (built === null) return regexNotHere;
    try {
      new RegExp(built.source, "du");
      return "";
    } catch (error) {
      return String(error.message);
    }
  };
  const regexPlace = (text, unit) => {
    let count = 0;
    let at = 0;
    for (const character of text) {
      if (at >= unit) return count;
      at += character.length;
      count += 1;
    }
    return count;
  };
  const regexFindAll = (pattern, text) => {
    const built = regexBrowser(pattern);
    if (built === null) return [];
    const found = new RegExp(built.source, "u").exec(text);
    if (found === null) return [];
    const start = regexPlace(text, found.index);
    const end = regexPlace(text, found.index + found[0].length);
    return [start, end];
  };
  const regexCapture = (pattern, text) => {
    const built = regexBrowser(pattern);
    if (built === null) return [];
    const found = new RegExp(built.source, "du").exec(text);
    if (found === null || found.indices === undefined) return [];
    const offsets = [];
    for (const span of found.indices) {
      if (span === undefined) {
        offsets.push(-1, -1);
      } else {
        offsets.push(regexPlace(text, span[0]), regexPlace(text, span[1]));
      }
    }
    return offsets;
  };
  const regexGroupNames = (pattern) => {
    const built = regexBrowser(pattern);
    return built === null ? [] : built.names;
  };

  Object.assign(exported, {
    regex_valid: regexValid,
    regex_find_all: regexFindAll,
    regex_capture: regexCapture,
    regex_group_names: regexGroupNames,
  });

  // part: zones needs: core
  // Time zones, from the database of the browser (PRG-58). A format of it is slow to make, so each
  // zone keeps its own.
  const zoneFormats = new Map();
  const zoneFormat = (name) => {
    const known = zoneFormats.get(name);
    if (known !== undefined || !/^[A-Za-z]/.test(name)) return known;
    const parts = ["year", "month", "day", "hour", "minute", "second"];
    const options = Object.fromEntries(parts.map((part) => [part, "numeric"]));
    let format;
    try {
      format = new Intl.DateTimeFormat("en-US-u-ca-gregory-nu-latn", {
        ...options,
        era: "short",
        hourCycle: "h23",
        timeZone: name,
      });
    } catch {
      return undefined;
    }
    // A browser takes a name in any letters, but only the one of the database counts.
    const found = format.resolvedOptions().timeZone;
    if (found !== name && found.toLowerCase() === name.toLowerCase()) return undefined;
    zoneFormats.set(name, format);
    return format;
  };
  // The last second that a `Date` can hold in every zone.
  const LAST_SECOND = 8_640_000_000_000n - 86_400n;
  const zoneOffset = (name, seconds) => {
    const format = zoneFormat(name);
    if (format === undefined) return 0n;
    let at = seconds > LAST_SECOND ? LAST_SECOND : seconds;
    if (at < -LAST_SECOND) at = -LAST_SECOND;
    const start = Number(at) * 1000;
    const part = {};
    for (const { type, value } of format.formatToParts(start)) part[type] = value;
    const year = part.era === "BC" ? 1 - Number(part.year) : Number(part.year);
    const shown = new Date(0);
    shown.setUTCFullYear(year, Number(part.month) - 1, Number(part.day));
    shown.setUTCHours(Number(part.hour), Number(part.minute), Number(part.second));
    return BigInt((shown.getTime() - start) / 1000);
  };

  Object.assign(exported, {
    zone_is_known: (name) => zoneFormat(name) !== undefined,
    zone_offset: zoneOffset,
  });

  // part: arrays needs: core
  const checkedPosition = (array, position, place) => {
    if (position < array.length) return position;
    const count = array.length === 1 ? "1 element" : `${array.length} elements`;
    return panicAt(`there is no element at position ${position} in an array with ${count}`, place);
  };

  // The arrays that only one variable can reach, which may therefore be changed in place
  // (EXP-07). The compiler takes an array out with `array_share` whenever the variable gives it to
  // someone else. The arrays themselves stay as they are, so foreign code sees nothing of this.
  const owned = new WeakSet();
  const owning = (copy) => {
    owned.add(copy);
    return copy;
  };

  // The arrays in fields of records in an array with the mark, which may be changed in place
  // while that outer array keeps the mark: each is noted with a value that stands for the outer
  // array (EXP-07). A note with the outer array itself would keep every old outer array alive
  // through the arrays that came from it. `array_release` takes a note away.
  const tokens = new WeakMap();
  const held = new WeakMap();
  const isHeld = (array, outer) => {
    const token = tokens.get(outer);
    return token !== undefined && held.get(array) === token && owned.has(outer);
  };
  const holding = (copy, outer) => {
    if (!owned.has(outer)) return copy;
    let token = tokens.get(outer);
    if (token === undefined) {
      token = {};
      tokens.set(outer, token);
    }
    held.set(copy, token);
    return copy;
  };

  Object.assign(exported, {
    array_length: (array) => array.length,
    array_element: (array, position, place) => array[checkedPosition(array, position, place)],
    array_with: (array, position, value, place) => array.with(checkedPosition(array, position, place), value),
    array_concat: (array, others) => array.concat(others),
    array_grow: (array, element) => {
      array.push(element);
      return array;
    },
    array_push: (array, element) => {
      const copy = array.slice();
      copy.push(element);
      return copy;
    },
    array_reverse: (array) => array.slice().reverse(),
    array_slice: (array, from, to) => array.slice(from, to),
    array_take: (array, count) => array.slice(0, count),
    array_share: (array) => {
      owned.delete(array);
      return array;
    },
    array_push_owned: (array, element) => {
      if (!owned.has(array)) return owning([...array, element]);
      array.push(element);
      return array;
    },
    array_with_owned: (array, position, value, place) => {
      const at = checkedPosition(array, position, place);
      if (!owned.has(array)) return owning(array.with(at, value));
      array[at] = value;
      return array;
    },
    array_concat_owned: (array, others) => {
      if (!owned.has(array)) return owning(array.concat(others));
      for (const element of others) array.push(element);
      return array;
    },
    array_take_owned: (array, count) => {
      if (!owned.has(array)) return owning(array.slice(0, count));
      if (count < array.length) array.length = count;
      return array;
    },
    array_push_held: (outer, array, element) => {
      if (!isHeld(array, outer)) return holding([...array, element], outer);
      array.push(element);
      return array;
    },
    array_with_held: (outer, array, position, value, place) => {
      const at = checkedPosition(array, position, place);
      if (!isHeld(array, outer)) return holding(array.with(at, value), outer);
      array[at] = value;
      return array;
    },
    array_concat_held: (outer, array, others) => {
      if (!isHeld(array, outer)) return holding(array.concat(others), outer);
      for (const element of others) array.push(element);
      return array;
    },
    array_release: (array) => {
      held.delete(array);
      return array;
    },
    array_sort_by: (array, compare) =>
      array.slice().sort((left, right) => {
        const order = compare(left, right).tag;
        return order === "Less" ? -1 : order === "Greater" ? 1 : 0;
      }),
    array_from_list: (list) => {
      const array = [];
      for (let rest = list; rest.tag === "Link"; rest = rest._1) array.push(rest._0);
      return array;
    },

  });

  // part: tasks needs: core, generators
  // `setTimeout` takes a signed 32-bit number of milliseconds.
  const MAX_WAIT = 2147483647n;
  const sleepCancelable = (millis, done) => {
    const handle = { timer: undefined, cancelled: false };
    const schedule = (left) => {
      if (handle.cancelled) return;
      if (left <= 0n) {
        handle.timer = globalThis.setTimeout(done, 0);
      } else if (left > MAX_WAIT) {
        handle.timer = globalThis.setTimeout(() => schedule(left - MAX_WAIT), Number(MAX_WAIT));
      } else {
        handle.timer = globalThis.setTimeout(done, Number(left));
      }
    };
    schedule(millis);
    return () => {
      handle.cancelled = true;
      globalThis.clearTimeout(handle.timer);
    };
  };

  // Two-stack deque with amortized O(1) push and pop at the front and back.
  const makeQueue = () => ({ front: [], back: [] });
  const pushBack = (queue, item) => queue.back.push(item);
  const pushFront = (queue, item) => queue.front.push(item);
  const popFront = (queue) => {
    if (queue.front.length === 0) {
      while (queue.back.length > 0) queue.front.push(queue.back.pop());
    }
    return queue.front.pop();
  };

  // Binary min-heap of simulated timers ordered by `(due, seq)` (EFF-24).
  const earlierTimer = (left, right) =>
    left.due < right.due || (left.due === right.due && left.seq < right.seq);
  const heapPush = (heap, item) => {
    let index = heap.length;
    heap.push(item);
    while (index > 0) {
      const parent = (index - 1) >> 1;
      if (!earlierTimer(heap[index], heap[parent])) break;
      [heap[index], heap[parent]] = [heap[parent], heap[index]];
      index = parent;
    }
  };
  const heapPop = (heap) => {
    const top = heap[0];
    const last = heap.pop();
    if (heap.length > 0) {
      heap[0] = last;
      let index = 0;
      while (true) {
        const left = index * 2 + 1;
        const right = left + 1;
        let best = index;
        if (left < heap.length && earlierTimer(heap[left], heap[best])) best = left;
        if (right < heap.length && earlierTimer(heap[right], heap[best])) best = right;
        if (best === index) break;
        [heap[index], heap[best]] = [heap[best], heap[index]];
        index = best;
      }
    }
    return top;
  };
  const heapPeek = (heap) => {
    while (heap.length > 0 && heap[0].cancelled) heapPop(heap);
    return heap[0];
  };

  // Returns an unstarted generator for `fn`, whether `fn` is plain, waiting, or dual.
  const startGenerator = (fn, ...values) => {
    const marker = fn[waits];
    if (marker === undefined) {
      return (function* () {
        return fn(...values);
      })();
    }
    return (marker === true ? fn : marker)(...values);
  };

  const createScheduler = (isSim) => ({
    isSim,
    now: 0n,
    nextSeq: 0,
    ready: makeQueue(),
    timers: isSim ? [] : null,
    activeTimers: 0,
    activePromises: 0,
    // The real timers and promise waits that are set, so that a late panic can stop them all.
    stops: new Set(),
    onTimer: null,
    rootTask: null,
    done: false,
    outcome: null,
    // How many tasks `spawn` has started, which numbers them for the message of EFF-43.
    spawned: 0,
  });

  const createTask = (scheduler, gen, scope) => ({
    scheduler,
    gen,
    scope,
    state: "waiting",
    started: false,
    cancelRequested: false,
    unwinding: false,
    deferDepth: 0,
    nextKind: "next",
    nextInput: undefined,
    nextIsPanic: false,
    onCancelWait: null,
    childScope: null,
    waiters: null,
    streams: null,
    status: null,
    result: undefined,
    error: undefined,
    isPanic: false,
    // Its number among the tasks of `spawn`, and what it waits for, for the message of EFF-43.
    number: 0,
    waitsFor: "",
    // What gives back a value that a channel gave it, if it is cancelled before it runs (EFF-23).
    handed: null,
  });

  const createScope = (scheduler, parentTask, handlers, isTimeout) => ({
    scheduler,
    parentTask,
    handlers,
    isTimeout,
    tasks: new Set(),
    bodyTask: null,
    bodyResult: undefined,
    suspended: false,
    cancelling: false,
    timedOut: false,
    hasFailure: false,
    failure: undefined,
    failureIsPanic: false,
    cancelTimer: null,
    closed: false,
    // What runs when the scope ends, such as closing its channels (EFF-23).
    finishers: null,
  });

  const scheduleTimer = (scheduler, millis, fire) => {
    const delay = millis < 0n ? 0n : millis;
    if (scheduler.isSim) {
      const entry = { due: scheduler.now + delay, seq: scheduler.nextSeq, cancelled: false, fire };
      scheduler.nextSeq += 1;
      heapPush(scheduler.timers, entry);
      return () => {
        entry.cancelled = true;
      };
    }
    scheduler.activeTimers += 1;
    let active = true;
    const stop = sleepCancelable(delay, () => {
      if (!active) return;
      active = false;
      scheduler.activeTimers -= 1;
      scheduler.stops.delete(cancel);
      fire();
      scheduler.onTimer();
    });
    const cancel = () => {
      if (!active) return;
      active = false;
      scheduler.activeTimers -= 1;
      scheduler.stops.delete(cancel);
      stop();
    };
    scheduler.stops.add(cancel);
    return cancel;
  };

  const enqueueNext = (scheduler, task, value, front = false) => {
    if (task.state !== "waiting") return;
    task.state = "ready";
    task.nextKind = "next";
    task.nextInput = value;
    task.nextIsPanic = false;
    if (front) pushFront(scheduler.ready, task);
    else pushBack(scheduler.ready, task);
  };

  const enqueueThrow = (scheduler, task, error, isPanic) => {
    if (task.state !== "waiting") return;
    task.state = "ready";
    task.nextKind = "throw";
    task.nextInput = error;
    task.nextIsPanic = isPanic;
    pushBack(scheduler.ready, task);
  };

  const enqueueReturn = (scheduler, task) => {
    if (task.state !== "waiting") return;
    if (!task.started) {
      finishTask(scheduler, task, "cancelled", undefined, false);
      return;
    }
    task.state = "ready";
    task.nextKind = "return";
    task.nextInput = undefined;
    task.nextIsPanic = false;
    pushBack(scheduler.ready, task);
  };

  const cancelTask = (scheduler, task) => {
    if (task.state === "done" || task.unwinding) return;
    task.cancelRequested = true;
    if (task.deferDepth > 0) return;
    for (const close of taskClosers) close(task);
    if (task.state === "waiting") {
      if (task.childScope !== null) {
        cancelScope(scheduler, task.childScope);
        return;
      }
      let finishLater = false;
      if (task.onCancelWait !== null) {
        const stop = task.onCancelWait;
        task.onCancelWait = null;
        finishLater = stop() === true;
      }
      if (!finishLater) enqueueReturn(scheduler, task);
    } else if (task.state === "ready") {
      if (!task.started) {
        finishTask(scheduler, task, "cancelled", undefined, false);
        return;
      }
      if (!(task.nextKind === "throw" && task.nextIsPanic)) {
        if (task.handed !== null) {
          const putBack = task.handed;
          task.handed = null;
          putBack();
        }
        task.nextKind = "return";
        task.nextInput = undefined;
        task.nextIsPanic = false;
      }
    }
  };

  const cancelScope = (scheduler, scope) => {
    if (scope.closed || scope.cancelling) return;
    scope.cancelling = true;
    if (scope.cancelTimer !== null) {
      const stop = scope.cancelTimer;
      scope.cancelTimer = null;
      stop();
    }
    for (const task of [...scope.tasks]) {
      cancelTask(scheduler, task);
    }
  };

  const finishScope = (scheduler, scope) => {
    if (scope.closed) return;
    scope.closed = true;
    if (scope.finishers !== null) {
      for (const finish of scope.finishers) finish();
      scope.finishers = null;
    }
    if (scope.cancelTimer !== null) {
      const stop = scope.cancelTimer;
      scope.cancelTimer = null;
      stop();
    }
    const parent = scope.parentTask;
    parent.childScope = null;
    const cancelParent = parent.cancelRequested && !parent.unwinding && parent.deferDepth === 0;
    if (scope.hasFailure) {
      if (cancelParent && !scope.failureIsPanic) {
        enqueueReturn(scheduler, parent);
      } else {
        enqueueThrow(scheduler, parent, scope.failure, scope.failureIsPanic);
      }
    } else if (cancelParent) {
      enqueueReturn(scheduler, parent);
    } else if (scope.isTimeout) {
      const value = scope.timedOut ? { tag: "None" } : { tag: "Some", _0: scope.bodyResult };
      enqueueNext(scheduler, parent, value, !scope.suspended);
    } else {
      enqueueNext(scheduler, parent, scope.bodyResult, !scope.suspended);
    }
  };

  // Gives `lock` to its first waiting task, if nobody holds it. The lock is free again however
  // the body ended (EFF-47).
  const releaseLock = (lock) => {
    lock.holder = null;
    while (lock.waiters.length > 0) {
      const waiter = lock.waiters.shift();
      if (waiter.state !== "waiting") continue;
      waiter.onCancelWait = null;
      if (waiter.cancelRequested) {
        enqueueReturn(waiter.scheduler, waiter);
        continue;
      }
      lock.holder = waiter;
      enqueueNext(waiter.scheduler, waiter, undefined);
      return;
    }
  };

  const finishTask = (scheduler, task, status, valueOrError, isPanic) => {
    if (task.state === "done") return;
    task.state = "done";
    task.gen = null;
    task.onCancelWait = null;
    task.childScope = null;
    task.status = status;
    if (status === "ok") {
      task.result = valueOrError;
    } else if (status === "failed") {
      task.error = valueOrError;
      task.isPanic = isPanic;
    }
    const scope = task.scope;
    if (scope !== null) {
      scope.tasks.delete(task);
      if (task === scope.bodyTask && status === "ok") {
        scope.bodyResult = valueOrError;
        if (scope.tasks.size > 0) scope.suspended = true;
      }
      if (status === "failed") {
        // The first failure wins (EFF-35); a panic that actually fires during cleanup overrides a
        // `Fail` so a panic is never caught (MODE-26, EXP-36).
        if (!scope.hasFailure || (isPanic && !scope.failureIsPanic)) {
          scope.hasFailure = true;
          scope.failure = valueOrError;
          scope.failureIsPanic = isPanic;
        }
        cancelScope(scheduler, scope);
      }
    }
    if (task.waiters !== null) {
      const waiters = task.waiters;
      task.waiters = null;
      for (const waiter of waiters) {
        if (waiter.state !== "waiting") continue;
        waiter.onCancelWait = null;
        if (status === "ok") {
          if (waiter.cancelRequested && !waiter.unwinding && waiter.deferDepth === 0) {
            enqueueReturn(scheduler, waiter);
          } else {
            enqueueNext(scheduler, waiter, valueOrError);
          }
        } else if (waiter.deferDepth === 0 && !waiter.unwinding) {
          cancelTask(scheduler, waiter);
        } else {
          enqueueThrow(scheduler, waiter, new Panic("waited on a task that was cancelled"), true);
        }
      }
    }
    if (scope !== null && scope.tasks.size === 0) {
      finishScope(scheduler, scope);
    }
    if (task === scheduler.rootTask) {
      scheduler.done = true;
      scheduler.outcome =
        status === "failed"
          ? { kind: "error", error: valueOrError, isPanic }
          : { kind: "ok", value: status === "ok" ? valueOrError : undefined };
    }
  };

  // Notes that a task waits for a promise of a foreign function, for what the end of the program says.
  const foreignWait = (req, isMain) => {
    const wait = { name: req.foreignName, isMain };
    if (req.foreignName !== undefined) foreignWaits.add(wait);
    return wait;
  };

  const handleRequest = (scheduler, task, req) => {
    if (task.cancelRequested && !task.unwinding && task.deferDepth === 0) {
      task.state = "ready";
      task.nextKind = "return";
      task.nextInput = undefined;
      task.nextIsPanic = false;
      return task;
    }
    if (req instanceof Wait) {
      if (task.scope !== null) task.scope.suspended = true;
      task.state = "waiting";
      task.waitsFor = "for a timer";
      task.onCancelWait = scheduleTimer(scheduler, req.millis, () => {
        task.onCancelWait = null;
        enqueueNext(scheduler, task, undefined);
      });
      return null;
    }
    if (req instanceof PromiseWait) {
      if (task.scope !== null) task.scope.suspended = true;
      task.state = "waiting";
      task.waitsFor = "for foreign code";
      let active = true;
      const foreign = foreignWait(req, task === scheduler.rootTask);
      const stop = () => {
        if (!active) return;
        active = false;
        foreignWaits.delete(foreign);
        scheduler.activePromises -= 1;
        scheduler.stops.delete(stop);
        if (req.cancel !== undefined) req.cancel();
      };
      task.onCancelWait = () => {
        if (req.waitsForFinish) return true;
        stop();
        return false;
      };
      scheduler.activePromises += 1;
      scheduler.stops.add(stop);
      const settle = (succeeded, value) => {
        if (!active) return;
        active = false;
        foreignWaits.delete(foreign);
        scheduler.activePromises -= 1;
        scheduler.stops.delete(stop);
        task.onCancelWait = null;
        if (task.cancelRequested && !task.unwinding && task.deferDepth === 0) {
          enqueueReturn(scheduler, task);
        } else if (succeeded) {
          enqueueNext(scheduler, task, value);
        } else {
          enqueueThrow(scheduler, task, value, false);
        }
        if (scheduler.onTimer !== null) scheduler.onTimer();
      };
      req.promise.then(
        (value) => settle(true, value),
        (error) => settle(false, error),
      );
      return null;
    }
    if (!(req instanceof TaskOp)) {
      finishTask(scheduler, task, "failed", new Panic("the program waited for something unknown"), true);
      return null;
    }
    switch (req.kind) {
      case OP_CANCEL:
        task.state = "ready";
        return task;
      case OP_CHECK:
        if (task.scope !== null) task.scope.suspended = true;
        task.state = "waiting";
        enqueueNext(scheduler, task, undefined);
        return null;
      case OP_LOCK: {
        const { lock } = req.data;
        if (lock.holder === null) {
          lock.holder = task;
          task.state = "ready";
          task.nextInput = undefined;
          return task;
        }
        if (task.scope !== null) task.scope.suspended = true;
        task.state = "waiting";
        task.waitsFor = "for a lock";
        lock.waiters.push(task);
        task.onCancelWait = () => {
          const index = lock.waiters.indexOf(task);
          if (index >= 0) lock.waiters.splice(index, 1);
        };
        return null;
      }
      case OP_SPAWN: {
        const { scope, fn } = req.data;
        if (scope.closed) {
          finishTask(scheduler, task, "failed", new Panic("the scope has already ended"), true);
          return null;
        }
        if (scope.cancelling) {
          const cancelled = createTask(scheduler, null, scope);
          cancelled.state = "done";
          cancelled.status = "cancelled";
          task.state = "ready";
          task.nextInput = cancelled;
          return task;
        }
        const child = createTask(scheduler, startGenerator(fn, scope.handlers), scope);
        scheduler.spawned += 1;
        child.number = scheduler.spawned;
        scope.tasks.add(child);
        enqueueNext(scheduler, child, undefined);
        task.state = "ready";
        task.nextInput = child;
        return task;
      }
      case OP_WAIT: {
        const target = req.data.task;
        if (target.state === "done") {
          if (target.status === "ok") {
            task.state = "ready";
            task.nextInput = target.result;
            return task;
          }
          task.state = "ready";
          if (task.deferDepth > 0 || task.unwinding) {
            task.nextKind = "throw";
            task.nextInput = new Panic("waited on a task that was cancelled");
            task.nextIsPanic = true;
          } else {
            task.cancelRequested = true;
            task.nextKind = "return";
          }
          return task;
        }
        if (task.scope !== null) task.scope.suspended = true;
        task.state = "waiting";
        task.waitsFor = `for task ${target.number}`;
        if (target.waiters === null) target.waiters = [];
        target.waiters.push(task);
        task.onCancelWait = () => {
          if (target.waiters === null) return;
          const index = target.waiters.indexOf(task);
          if (index >= 0) target.waiters.splice(index, 1);
        };
        return null;
      }
      case OP_SCOPE: {
        const { body, handlers } = req.data;
        const scope = createScope(scheduler, task, handlers, false);
        const bodyTask = createTask(scheduler, startGenerator(body, scope, handlers), scope);
        scope.bodyTask = bodyTask;
        scope.tasks.add(bodyTask);
        task.state = "waiting";
        task.childScope = scope;
        bodyTask.state = "ready";
        return bodyTask;
      }
      case OP_TIMEOUT: {
        const { millis, body, handlers } = req.data;
        const scope = createScope(scheduler, task, handlers, true);
        // Register the deadline before starting `body` so ties at the same time fire it first.
        scope.cancelTimer = scheduleTimer(scheduler, millis, () => {
          scope.cancelTimer = null;
          if (!scope.closed && !scope.cancelling) {
            scope.timedOut = true;
            scope.suspended = true;
            cancelScope(scheduler, scope);
          }
        });
        const bodyTask = createTask(scheduler, startGenerator(body, handlers), scope);
        scope.bodyTask = bodyTask;
        scope.tasks.add(bodyTask);
        task.state = "waiting";
        task.childScope = scope;
        bodyTask.state = "ready";
        return bodyTask;
      }
      case OP_PARK: {
        const now = req.data(task);
        if (now !== null) {
          task.state = "ready";
          task.nextInput = now.value;
          return task;
        }
        if (task.scope !== null) task.scope.suspended = true;
        task.state = "waiting";
        return null;
      }
      default:
        finishTask(scheduler, task, "failed", new Panic("the program waited for something unknown"), true);
        return null;
    }
  };

  // A line for each task that waits, in the order of their numbers (EFF-43). The body of a scope
  // is the task that opened it, and a task that waits for its scope has no line of its own.
  const waitLines = (scheduler) => {
    const lines = [];
    const visit = (task, number) => {
      if (task.childScope !== null) {
        const scope = task.childScope;
        for (const child of scope.tasks) visit(child, child === scope.bodyTask ? number : child.number);
      } else if (task.state === "waiting") {
        lines.push({ number, waitsFor: task.waitsFor });
      }
    };
    if (scheduler.rootTask !== null) visit(scheduler.rootTask, 0);
    lines.sort((left, right) => left.number - right.number);
    const first = scheduler.isSim ? "the body of `async.simulate`" : "`main`";
    const name = (number) => (number === 0 ? first : `task ${number}`);
    return lines.map((line) => `\n  ${name(line.number)} waits ${line.waitsFor}`).join("");
  };

  // Steps `initialTask` until it suspends, ends, or yields a request meant for an outer scheduler.
  const stepTask = (scheduler, initialTask) => {
    let task = initialTask;
    while (task !== null) {
      if (task.state !== "ready") return null;
      task.state = "running";
      task.started = true;
      task.handed = null;
      const kind = task.nextKind;
      const input = task.nextInput;
      const inputIsPanic = task.nextIsPanic;
      task.nextKind = "next";
      task.nextInput = undefined;
      task.nextIsPanic = false;
      if (kind === "return") task.unwinding = true;
      const prevTask = currentTask;
      currentTask = task;
      hasPanicked = kind === "throw" && inputIsPanic;
      let step;
      let threw = false;
      let thrown;
      try {
        if (kind === "return") step = task.gen.return();
        else if (kind === "throw") step = task.gen.throw(input);
        else step = task.gen.next(input);
      } catch (error) {
        threw = true;
        thrown = error;
      } finally {
        currentTask = prevTask;
      }
      if (threw) {
        const isPanic = hasPanicked || thrown instanceof Panic || thrown instanceof RangeError;
        if (isPanic) hasPanicked = true;
        finishTask(scheduler, task, "failed", thrown, isPanic);
        return null;
      }
      if (step.done) {
        finishTask(scheduler, task, task.unwinding ? "cancelled" : "ok", step.value, false);
        return null;
      }
      const req = step.value;
      if (task.cancelRequested && !task.unwinding && task.deferDepth === 0) {
        task.state = "ready";
        task.nextKind = "return";
        continue;
      }
      if (scheduler.isSim && req?.scheduler !== undefined && req.scheduler !== scheduler) {
        const doneWait =
          req instanceof TaskOp &&
          req.kind === OP_WAIT &&
          req.data.task.state === "done" &&
          req.data.task.status === "ok";
        if (!doneWait) {
          task.state = "waiting";
          return { task, req };
        }
      }
      task = handleRequest(scheduler, task, req);
    }
    return null;
  };

  // Starts the real-time task scheduler when `main` executes its first task operation.
  const runRealScheduler = (running, firstOp, owner) => {
    const scheduler = createScheduler(false);
    const root = createTask(scheduler, running, null);
    root.started = true;
    root.state = "running";
    scheduler.rootTask = root;
    let pumping = false;
    let reported = false;
    const finish = () => {
      if (reported) return;
      reported = true;
      stopCurrentMain = () => {};
      if (scheduler.outcome.kind === "ok") {
        report(undefined, exitCodeOf(scheduler.outcome.value));
        return;
      }
      const { error, isPanic } = scheduler.outcome;
      hasPanicked = isPanic;
      const outcome = catchOutcome(error, owner);
      if (outcome === undefined) {
        printRest();
        throw error;
      }
      report(outcome);
    };
    cancelWait = () => {
      reported = true;
      for (const stop of [...scheduler.stops]) stop();
      closeAll();
    };
    let pump = (initial = undefined) => {
      if (pumping || reported) return;
      pumping = true;
      isRunning = true;
      let steps = 0;
      try {
        let next = initial;
        while (!scheduler.done) {
          if (next === undefined) {
            const waiting = scheduler.activeTimers > 0 || scheduler.activePromises > 0;
            if (steps >= 256 && waiting) {
              const pending = popFront(scheduler.ready);
              if (pending !== undefined) {
                pushFront(scheduler.ready, pending);
                globalThis.setTimeout(() => pump(), 0);
                return;
              }
              break;
            }
            next = popFront(scheduler.ready);
            if (next === undefined) break;
          }
          const task = next;
          next = undefined;
          if (task.state !== "ready") continue;
          steps += 1;
          const forwarded = stepTask(scheduler, task);
          if (forwarded !== null) {
            panic("the program waited for something unknown");
          }
        }
        if (scheduler.done) {
          finish();
        } else if (scheduler.activeTimers === 0 && scheduler.activePromises === 0) {
          hasPanicked = true;
          reported = true;
          report({
            panic: `the program cannot go on: every task waits, and nothing can wake one${waitLines(scheduler)}`,
          });
        }
      } finally {
        isRunning = false;
        pumping = false;
      }
    };
    scheduler.onTimer = () => pump();
    stopCurrentMain = () => {
      if (scheduler.done) return;
      cancelTask(scheduler, root);
      pump();
    };
    isRunning = true;
    let first;
    try {
      first = handleRequest(scheduler, root, firstOp);
    } catch (error) {
      isRunning = false;
      const outcome = catchOutcome(error, owner);
      if (outcome === undefined) throw error;
      report(outcome);
      return;
    }
    isRunning = false;
    pump(first ?? undefined);
  };

  function* asyncScope(body, handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    try {
      return yield new TaskOp(OP_SCOPE, scheduler, { body, handlers });
    } catch (error) {
      throw passOn(error);
    }
  }
  function* asyncSpawn(scope, fn) {
    return yield new TaskOp(OP_SPAWN, scope.scheduler, { scope, fn });
  }
  function* asyncWait(task) {
    return yield new TaskOp(OP_WAIT, task.scheduler, { task });
  }
  function* asyncCheck(handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    return yield new TaskOp(OP_CHECK, scheduler, undefined);
  }
  function* asyncTimeout(millis, body, handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    try {
      return yield new TaskOp(OP_TIMEOUT, scheduler, { millis, body, handlers });
    } catch (error) {
      throw passOn(error);
    }
  }
  const asyncLock = () => ({ holder: null, waiters: [] });
  function* asyncAlone(lock, body, handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    if (scheduler === undefined) panic("tasks cannot run under a handler for `Async` alone");
    const task = currentTask;
    if (scheduler !== REAL && (task === null || task.scheduler !== scheduler)) {
      panic("tasks cannot run under a handler for `Async` alone");
    }
    if (task !== null && lock.holder === task) panic("this task already holds the lock");
    try {
      yield new TaskOp(OP_LOCK, scheduler === REAL ? (task?.scheduler ?? REAL) : scheduler, { lock });
      return yield* call(body, handlers);
    } finally {
      const holder = currentTask;
      if (holder !== null && lock.holder === holder) releaseLock(lock);
    }
  }

  Object.assign(system, {
    Async: {
      sleep: waiting(function* (millis) {
        yield new Wait(millis, REAL);
      }),
      [schedulerOf]: REAL,
    },
  });
  Object.assign(exported, {
    async_scope: asyncScope,
    async_spawn: asyncSpawn,
    async_wait: asyncWait,
    async_check: asyncCheck,
    async_timeout: asyncTimeout,
    async_lock: asyncLock,
    async_alone: asyncAlone,

    // Runs a `main` that waits with `Async`, keeping the program alive via `setTimeout`.
    startWaiting: (main, values) => {
      hasPanicked = false;
      watchEnd();
      const owner = {};
      const fail = (text) => ({
        raise: (error) => {
          throw new Stop(owner, { error: text(error) });
        },
        format: (error) => text(error),
        [lasting]: true,
      });
      let running;
      isRunning = true;
      try {
        values();
        running = main(fail);
      } catch (error) {
        const outcome = catchOutcome(error, owner);
        isRunning = false;
        if (outcome === undefined) {
          printRest();
          throw error;
        }
        report(outcome);
        return;
      }
      isRunning = false;
      let code = 0;
      const step = (input, isThrow = false, isReturn = false) => {
        if (hasPanicked) return;
        isRunning = true;
        let outcome;
        let handoff;
        try {
          const next = isReturn
            ? running.return()
            : isThrow
              ? running.throw(input)
              : running.next(input);
          if (next.done) code = exitCodeOf(next.value);
          if (!next.done) {
            if (next.value instanceof Wait) {
              cancelWait = sleepCancelable(next.value.millis, () => step());
              return;
            }
            if (next.value instanceof PromiseWait) {
              const wait = next.value;
              let active = true;
              const foreign = foreignWait(wait, true);
              const stop = () => {
                if (!active) return;
                active = false;
                foreignWaits.delete(foreign);
                if (wait.cancel !== undefined) wait.cancel();
              };
              cancelWait = stop;
              wait.promise.then(
                (value) => {
                  if (!active) return;
                  active = false;
                  foreignWaits.delete(foreign);
                  cancelWait = () => {};
                  step(value);
                },
                (error) => {
                  if (!active) return;
                  active = false;
                  foreignWaits.delete(foreign);
                  cancelWait = () => {};
                  step(error, true);
                },
              );
              return;
            }
            if (next.value instanceof TaskOp) {
              handoff = next.value;
            } else {
              panic("the program waited for something unknown");
            }
          }
        } catch (error) {
          outcome = catchOutcome(error, owner);
          if (outcome === undefined) {
            printRest();
            throw error;
          }
        } finally {
          isRunning = false;
        }
        if (handoff !== undefined) {
          runRealScheduler(running, handoff, owner);
          return;
        }
        report(outcome, code);
      };
      let unwinding = false;
      stopCurrentMain = () => {
        if (unwinding) return;
        unwinding = true;
        const cancel = cancelWait;
        cancelWait = () => {};
        cancel();
        step(undefined, false, true);
      };
      installStopSignals();
      step();
    },
  });

  // part: simulate needs: core, generators, tasks
  const advanceSimClock = (scheduler) => {
    const earliest = heapPeek(scheduler.timers);
    if (earliest === undefined) return false;
    scheduler.now = earliest.due;
    while (true) {
      const timer = heapPeek(scheduler.timers);
      if (timer === undefined || timer.due > scheduler.now) break;
      heapPop(scheduler.timers);
      if (!timer.cancelled) timer.fire();
    }
    return true;
  };

  const startSimulation = (body, handlers, asyncKey) => {
    const scheduler = createScheduler(true);
    const simAsync = {
      sleep: waiting(function* (millis) {
        yield new Wait(millis, scheduler);
      }),
      [schedulerOf]: scheduler,
    };
    const innerHandlers =
      handlers === undefined ? { [asyncKey]: simAsync } : { ...handlers, [asyncKey]: simAsync };
    const root = createTask(scheduler, startGenerator(body, innerHandlers), null);
    scheduler.rootTask = root;
    enqueueNext(scheduler, root, undefined);
    return scheduler;
  };

  const SIM_DEADLOCK = "`async.simulate` cannot go on: every task waits, and nothing can wake one";

  const asyncSimulate = (body, handlers, asyncKey) => {
    const scheduler = startSimulation(body, handlers, asyncKey);
    const prevHasPanicked = hasPanicked;
    while (!scheduler.done) {
      const next = popFront(scheduler.ready);
      if (next !== undefined) {
        const forwarded = stepTask(scheduler, next);
        if (forwarded !== null) {
          panic("code inside `async.simulate` waited on a task or handler from outside");
        }
        continue;
      }
      if (!advanceSimClock(scheduler)) panic(SIM_DEADLOCK + waitLines(scheduler));
    }
    if (scheduler.outcome.kind === "error") {
      hasPanicked = scheduler.outcome.isPanic || prevHasPanicked;
      throw passOn(scheduler.outcome.error);
    }
    hasPanicked = prevHasPanicked;
    return scheduler.outcome.value;
  };

  const resumeForwarded = (scheduler, task, value, throwing) => {
    task.state = "ready";
    if (throwing) {
      task.nextKind = "throw";
      task.nextInput = value;
      task.nextIsPanic = hasPanicked || value instanceof Panic || value instanceof RangeError;
    } else {
      task.nextKind = "next";
      task.nextInput = value;
      task.nextIsPanic = false;
    }
    pushFront(scheduler.ready, task);
  };

  function* asyncSimulateWaiting(body, handlers, asyncKey) {
    const scheduler = startSimulation(body, handlers, asyncKey);
    const prevHasPanicked = hasPanicked;
    let deadlocked = false;
    let suspended = null;
    try {
      while (!scheduler.done) {
        const next = popFront(scheduler.ready);
        if (next === undefined) {
          if (!advanceSimClock(scheduler)) {
            deadlocked = true;
            panic(SIM_DEADLOCK + waitLines(scheduler));
          }
          continue;
        }
        const forwarded = stepTask(scheduler, next);
        if (forwarded === null) continue;
        suspended = forwarded;
        const outer = currentTask;
        const protect = outer !== null && (forwarded.task.deferDepth > 0 || forwarded.task.unwinding);
        if (protect) outer.deferDepth += 1;
        let value;
        let throwing = false;
        try {
          value = yield forwarded.req;
        } catch (error) {
          value = error;
          throwing = true;
        } finally {
          if (protect) outer.deferDepth -= 1;
        }
        suspended = null;
        resumeForwarded(scheduler, forwarded.task, value, throwing);
        if (outer !== null && outer.cancelRequested && !outer.unwinding && outer.deferDepth === 0) {
          yield CANCEL_CHECK;
        }
      }
    } finally {
      if (!scheduler.done && !deadlocked) {
        if (suspended !== null) {
          const { task } = suspended;
          suspended = null;
          enqueueReturn(scheduler, task);
        }
        cancelTask(scheduler, scheduler.rootTask);
        while (!scheduler.done) {
          const next = popFront(scheduler.ready);
          if (next === undefined) {
            if (!advanceSimClock(scheduler)) {
              deadlocked = true;
              panic(SIM_DEADLOCK + waitLines(scheduler));
            }
            continue;
          }
          const forwarded = stepTask(scheduler, next);
          if (forwarded === null) continue;
          let value;
          let throwing = false;
          try {
            value = yield forwarded.req;
          } catch (error) {
            value = error;
            throwing = true;
          }
          resumeForwarded(scheduler, forwarded.task, value, throwing);
        }
      }
      if (!deadlocked) {
        hasPanicked =
          scheduler.done && scheduler.outcome.kind === "error"
            ? scheduler.outcome.isPanic || prevHasPanicked
            : prevHasPanicked;
      }
    }
    if (scheduler.outcome.kind === "error") throw passOn(scheduler.outcome.error);
    return scheduler.outcome.value;
  }

  Object.assign(exported, {
    async_simulate: asyncSimulate,
    async_simulateWaiting: asyncSimulateWaiting,
  });

  // part: channels needs: core, generators, tasks
  // Channels between tasks (EFF-23). Values wait in `values`, and tasks wait in `receivers` and
  // `senders` in the order in which they came. A value goes straight to a receiver that waits; if
  // that receiver is cancelled before it runs, the value goes back to the front of the channel.
  const firstOf = (waiting) => waiting.keys().next().value;

  const wakeWith = (channel, task, value) => {
    task.onCancelWait = null;
    enqueueNext(channel.scheduler, task, value);
  };

  const giveTo = (channel, receiver, value) => {
    channel.receivers.delete(receiver);
    wakeWith(channel, receiver, { tag: "Some", _0: value });
    receiver.handed = () => giveBack(channel, value);
  };

  const giveBack = (channel, value) => {
    if (channel.dropped) return;
    const receiver = firstOf(channel.receivers);
    if (receiver !== undefined) {
      giveTo(channel, receiver, value);
      return;
    }
    pushFront(channel.values, value);
    channel.count += 1;
  };

  const sendNow = (channel, task, value) => {
    if (channel.closed) return { value: false };
    const receiver = firstOf(channel.receivers);
    if (receiver !== undefined) {
      giveTo(channel, receiver, value);
      return { value: true };
    }
    if (channel.count < channel.capacity) {
      pushBack(channel.values, value);
      channel.count += 1;
      return { value: true };
    }
    channel.senders.set(task, value);
    task.waitsFor = `to send to channel ${channel.number}, which is full`;
    task.onCancelWait = () => {
      channel.senders.delete(task);
    };
    return null;
  };

  const receiveNow = (channel, task) => {
    if (channel.count > 0) {
      const value = popFront(channel.values);
      channel.count -= 1;
      const sender = firstOf(channel.senders);
      if (sender !== undefined) {
        pushBack(channel.values, channel.senders.get(sender));
        channel.count += 1;
        channel.senders.delete(sender);
        wakeWith(channel, sender, true);
      }
      return { value: { tag: "Some", _0: value } };
    }
    if (channel.closed) return { value: { tag: "None" } };
    channel.receivers.add(task);
    task.waitsFor = `to receive from channel ${channel.number}`;
    task.onCancelWait = () => {
      channel.receivers.delete(task);
    };
    return null;
  };

  const closeChannel = (channel) => {
    if (channel.closed) return;
    channel.closed = true;
    if (channel.whenClosed !== null) channel.whenClosed();
    const receivers = [...channel.receivers.keys()];
    channel.receivers.clear();
    for (const receiver of receivers) wakeWith(channel, receiver, { tag: "None" });
    const senders = [...channel.senders.keys()];
    channel.senders.clear();
    for (const sender of senders) wakeWith(channel, sender, false);
  };

  // A channel of no scope. Its owner says with `whenClosed` what happens when it is closed, and
  // drops it with `dropChannel` when the owner ends.
  const makeChannel = (scheduler, capacity) => {
    scheduler.channels = (scheduler.channels ?? 0) + 1;
    return {
      scheduler,
      number: scheduler.channels,
      capacity,
      values: makeQueue(),
      count: 0,
      receivers: new Set(),
      senders: new Map(),
      closed: false,
      dropped: false,
      whenClosed: null,
    };
  };

  // Closes the channel and drops the values in it, as the end of its scope does.
  const dropChannel = (channel) => {
    closeChannel(channel);
    channel.dropped = true;
    channel.values = makeQueue();
    channel.count = 0;
  };

  const asyncChannel = (scope, capacity) => {
    if (capacity < 1) panic("a channel needs room for at least one value");
    if (scope.closed) panic("the scope has already ended");
    const channel = makeChannel(scope.scheduler, capacity);
    if (scope.finishers === null) scope.finishers = [];
    scope.finishers.push(() => dropChannel(channel));
    return channel;
  };

  function* asyncSend(channel, value) {
    return yield new TaskOp(OP_PARK, channel.scheduler, (task) => sendNow(channel, task, value));
  }
  function* asyncReceive(channel) {
    return yield new TaskOp(OP_PARK, channel.scheduler, (task) => receiveNow(channel, task));
  }

  Object.assign(exported, {
    async_channel: asyncChannel,
    async_send: asyncSend,
    async_receive: asyncReceive,
    async_close: closeChannel,
  });

  // part: publishers needs: channels, core, tasks
  // Sending without waiting (EFF-23), and publishers (EFF-48), apart from the channels so that a
  // program that does not use them does not grow.
  const trySend = (channel, value) => {
    if (channel.closed) return false;
    const receiver = firstOf(channel.receivers);
    if (receiver !== undefined) {
      giveTo(channel, receiver, value);
      return true;
    }
    if (channel.count < channel.capacity) {
      pushBack(channel.values, value);
      channel.count += 1;
      return true;
    }
    return false;
  };

  // A publisher keeps the channels of its subscribers in the order in which they came. A channel
  // leaves the publisher as soon as it is closed, by its subscriber or by `publish`, so a
  // subscriber that leaves keeps nothing in the publisher or its scope. When the scope of the
  // publisher ends, it drops the channels that are left.
  const asyncPublisher = (scope) => {
    if (scope.closed) panic("the scope has already ended");
    const publisher = { scope, subscribers: new Set() };
    if (scope.finishers === null) scope.finishers = [];
    scope.finishers.push(() => {
      for (const channel of [...publisher.subscribers]) dropChannel(channel);
    });
    return publisher;
  };

  const asyncSubscribe = (publisher, capacity) => {
    const { scope } = publisher;
    if (capacity < 1) panic("a channel needs room for at least one value");
    if (scope.closed) panic("the scope has already ended");
    const channel = makeChannel(scope.scheduler, capacity);
    channel.whenClosed = () => publisher.subscribers.delete(channel);
    publisher.subscribers.add(channel);
    return channel;
  };

  // A subscriber without room is closed, so it learns that it missed a value.
  const asyncPublish = (publisher, value) => {
    for (const channel of [...publisher.subscribers]) {
      if (!trySend(channel, value)) closeChannel(channel);
    }
  };

  const asyncSubscribers = (publisher) => publisher.subscribers.size;

  Object.assign(exported, {
    async_try_send: trySend,
    async_publisher: asyncPublisher,
    async_subscribe: asyncSubscribe,
    async_publish: asyncPublish,
    async_subscribers: asyncSubscribers,
  });
  // part: catching needs: core
  // The message of the panic that ended `body`, as `Some`, or `None` if `body` came to its end. The
  // panic has passed everything inside of `body` as it passes a program, so no `defer` expression
  // of it has run. A test goes on afterwards, so the program is not "panicked" any more (MOD-30). A
  // failure or a stop of a handler is no panic and goes on.
  const caughtPanic = (error, before) => {
    const message = panicText(error);
    if (message === undefined) throw error;
    hasPanicked = before;
    return { tag: "Some", _0: message };
  };
  const catchPanic = (body, handlers) => {
    const before = hasPanicked;
    try {
      body(handlers);
    } catch (error) {
      return caughtPanic(error, before);
    }
    return { tag: "None" };
  };
  function* catchPanicWaiting(body, handlers) {
    const before = hasPanicked;
    try {
      yield* call(body, handlers);
    } catch (error) {
      return caughtPanic(error, before);
    }
    return { tag: "None" };
  }

  Object.assign(exported, {
    catch_panic: catchPanic,
    catch_panic_waiting: catchPanicWaiting,
  });

  // part: foreign needs: core, numbers
  // Foreign code that catches a panic does not let the program go on.
  const back = () => {
    if (hasPanicked) panic("foreign code went on after a panic");
  };

  // A function of the program that is passed to foreign code. Foreign code can call it later, from
  // a timer or when a person clicks, when nothing of the program runs. A panic then ends the
  // program as any other does: it is reported, and what foreign code calls afterwards does
  // nothing.
  const called =
    (run) =>
    (...values) => {
      if (isRunning) {
        back();
        try {
          return run(...values);
        } catch (error) {
          // Foreign code can catch this too.
          if (error instanceof RangeError) hasPanicked = true;
          throw error;
        }
      }
      if (hasPanicked) return undefined;
      isRunning = true;
      try {
        return run(...values);
      } catch (error) {
        // Only the handler of `main` for `Fail` can stop code in a later call (FFI-27).
        const found = error instanceof Stop ? error.value : { panic: panicWithCalls(error) };
        if (found.panic === undefined && !(error instanceof Stop)) throw error;
        hasPanicked = true;
        reportLate(found);
        return undefined;
      } finally {
        isRunning = false;
      }
    };

  // How values cross to foreign code and back (FFI-23). A shape says what a value is. A value that
  // comes from foreign code is checked against its shape, and arrays, records, and variants are
  // copied, so that foreign code cannot change them later. In foreign code, `None` is `null` and
  // `Some(x)` is `x`, and a function checks what it is called with. The parts of a value wait in a
  // list instead of in calls inside of calls, so that a long list does not use up the stack.
  const wrongValue = Symbol("wrong");
  const leaf = (name, take) => ({ kind: "leaf", name, take });
  const foreignInteger = (type) => {
    const { smallest, largest, big } = integers[type];
    return leaf(`\`${type}\``, (value) => {
      const fits = big ? typeof value === "bigint" : Number.isInteger(value);
      if (!fits || value < smallest || value > largest) return wrongValue;
      return value === 0 ? 0 : value;
    });
  };
  const isText = (value) => typeof value === "string" && value.isWellFormed();
  const either = (names) =>
    names.length < 3 ? names.join(" or ") : `${names.slice(0, -1).join(", ")}, or ${names.at(-1)}`;
  const shapes = {
    unit: leaf("`Unit`", (value) => (value === undefined ? value : wrongValue)),
    bool: leaf("`Bool`", (value) => (typeof value === "boolean" ? value : wrongValue)),
    f32: leaf("`f32`", (value) => {
      const fits = typeof value === "number" && (Number.isNaN(value) || Math.fround(value) === value);
      return fits ? value : wrongValue;
    }),
    f64: leaf("`f64`", (value) => (typeof value === "number" ? value : wrongValue)),
    char: leaf("`Char`", (value) => (isText(value) && Array.from(value).length === 1 ? value : wrongValue)),
    string: leaf("`String`", (value) => (isText(value) ? value : wrongValue)),
    any: { kind: "any" },
    array: (element) => ({ kind: "array", element }),
    tuple: (parts) => ({ kind: "tuple", parts, name: `a tuple, an array of ${parts.length} values` }),
    record: (fields) => ({ kind: "record", fields }),
    option: (inside) => ({ kind: "option", inside }),
    variants: (type, variants) => {
      const tags = either(variants.map(([tag]) => `"${tag}"`));
      const name = `an object with the \`tag\` ${tags}, for \`${type}\``;
      return { kind: "variants", variants: new Map(variants), name };
    },
    function: (parameters, result) => ({ kind: "function", parameters, result }),
    defined: (place) => ({ kind: "defined", place }),
    // What the program knows about one foreign function.
    border: (name, defined, parameters, result) => ({ name, defined, parameters, result }),
    // Calls a foreign function with the values of the program and the handlers around the call,
    // and checks what it returns.
    call: (border, run, values, handlers) =>
      callForeign(border, { parameters: border.parameters, result: border.result }, run, values, handlers),
    // Calls a foreign function that returns a promise, and waits for it while other tasks run
    // (FFI-12). A value that is not a promise counts as one that is resolved with it, as for
    // `await`. What a rejected promise gives goes on as an exception of foreign code does.
    // Cancelling the task drops what the promise is settled with later.
    wait: function* (border, run, values, handlers) {
      if (currentTask?.scheduler.isSim) {
        panic(`the foreign function \`${border.name}\` waits for a promise, which \`async.simulate\` cannot do`);
      }
      const promise = callForeign(border, { parameters: border.parameters, result: shapes.any }, run, values, handlers);
      const value = yield new PromiseWait(Promise.resolve(promise), undefined, false, border.name);
      return returned(border, border.result, value, "resolved its promise with");
    },
  };
  for (const type of Object.keys(integers)) shapes[type] = foreignInteger(type);
  const resolveShape = (border, shape) => {
    while (shape.kind === "defined") shape = border.defined[shape.place];
    return shape;
  };
  // Builds a value from `work`, where each entry is a shape, a value, and where the result goes. An
  // entry without a shape is a function to call when the parts before it are done.
  const build = (border, work, one) => {
    const answer = {};
    work[0][2] = answer;
    const later = [];
    while (work.length > 0) {
      const [shape, value, into, key] = work.pop();
      if (shape === null) {
        value();
        continue;
      }
      const built = one(resolveShape(border, shape), value, later);
      if (Array.isArray(into)) into[key] = built;
      else Object.defineProperty(into, key, { value: built, enumerable: true, writable: true });
      // The first part is looked at first.
      while (later.length > 0) work.push(later.pop());
    }
    return answer.value;
  };
  // A value from foreign code. `did` says what foreign code did with it, for the message.
  const takeValue = (border, shape, value, did) => {
    const wrong = (what) => panic(`the foreign function \`${border.name}\` ${did} a value that is not ${what}`);
    // The objects around the part that is looked at. A value of the program cannot contain itself.
    const around = new Set();
    const enter = (value) => {
      if (around.has(value)) panic(`the foreign function \`${border.name}\` ${did} a value that contains itself`);
      around.add(value);
    };
    // After the parts of the object.
    const leave = (value, later) => later.push([null, () => around.delete(value)]);
    const one = (shape, value, later) => {
      switch (shape.kind) {
        case "any":
          return value;
        case "leaf": {
          const taken = shape.take(value);
          return taken === wrongValue ? wrong(shape.name) : taken;
        }
        case "array":
        case "tuple": {
          const isTuple = shape.kind === "tuple";
          const name = isTuple ? shape.name : "`Array`";
          if (!Array.isArray(value) || (isTuple && value.length !== shape.parts.length)) wrong(name);
          enter(value);
          const array = [];
          for (let position = 0; position < value.length; position += 1) {
            // An array can have holes.
            if (!Object.hasOwn(value, position)) wrong(name);
            array.push(undefined);
            later.push([isTuple ? shape.parts[position] : shape.element, value[position], array, position]);
          }
          leave(value, later);
          return array;
        }
        case "record": {
          if (typeof value !== "object" || value === null || Array.isArray(value)) wrong("a record");
          enter(value);
          const record = {};
          for (const [name, field] of shape.fields) {
            // What an object inherits is not a field of it.
            if (!Object.hasOwn(value, name)) wrong("a record");
            later.push([field, value[name], record, name]);
          }
          leave(value, later);
          return record;
        }
        case "option": {
          if (value === null || value === undefined) return { tag: "None" };
          const some = { tag: "Some" };
          later.push([shape.inside, value, some, "_0"]);
          return some;
        }
        case "variants": {
          const isObject = typeof value === "object" && value !== null && Object.hasOwn(value, "tag");
          const tag = isObject ? value.tag : undefined;
          const fields = shape.variants.get(tag);
          if (fields === undefined) wrong(shape.name);
          enter(value);
          const variant = { tag };
          for (const [name, field] of fields) {
            if (!Object.hasOwn(value, name)) wrong(shape.name);
            later.push([field, value[name], variant, name]);
          }
          leave(value, later);
          return variant;
        }
        case "function":
          return typeof value === "function" ? fromForeignFunction(border, shape, value) : wrong("a function");
      }
    };
    return build(border, [[shape, value, null, "value"]], one);
  };
  // A value that foreign code returns. Foreign code that caught a panic of the program does not
  // go on, and reading a field can run foreign code, which can call the program and catch its panic.
  const returned = (border, shape, value, did) => {
    back();
    if (shape === shapes.unit) return undefined;
    const taken = takeValue(border, shape, value, did);
    back();
    return taken;
  };
  // A value that the program passes to foreign code during the call `passing`.
  const give = (border, shape, value, passing) => {
    if (shape.kind === "any") return value;
    const one = (shape, value, later) => {
      switch (shape.kind) {
        case "any":
        case "leaf":
          return value;
        case "array":
        case "tuple": {
          const array = [];
          for (let position = 0; position < value.length; position += 1) {
            array.push(undefined);
            later.push([shape.kind === "tuple" ? shape.parts[position] : shape.element, value[position], array, position]);
          }
          return array;
        }
        case "record": {
          const record = {};
          for (const [name, field] of shape.fields) later.push([field, value[name], record, name]);
          return record;
        }
        case "option": {
          if (value.tag === "None") return null;
          const inside = value._0;
          if (inside === undefined || inside === null) {
            panic(`the foreign function \`${border.name}\` was given \`Some\` of a value that JavaScript cannot tell from \`None\``);
          }
          return one(resolveShape(border, shape.inside), inside, later);
        }
        case "variants": {
          const variant = { tag: value.tag };
          for (const [name, field] of shape.variants.get(value.tag)) {
            later.push([field, value[name], variant, name]);
          }
          return variant;
        }
        case "function":
          return toForeignFunction(border, shape, value, passing);
      }
    };
    return build(border, [[shape, value, null, "value"]], one);
  };
  // Calls a function of foreign code. The functions that it gets use the handlers around this call
  // (FFI-27). A failure that passes through foreign code to a handler of the program has to reach
  // it: foreign code that catches it does not go on.
  const callForeign = (border, shape, run, values, handlers, did = "returned") => {
    const passing = { name: border.name, handlers, isRunning: true, escaped: undefined };
    let result;
    try {
      const passed = shape.parameters.map((parameter, position) => give(border, parameter, values[position], passing));
      result = run(...passed);
    } catch (error) {
      if (error === passing.escaped) passing.escaped = undefined;
      throw error;
    } finally {
      passing.isRunning = false;
    }
    if (passing.escaped !== undefined) panic("foreign code went on after a failure of the program passed through it");
    return returned(border, shape.result, result, did);
  };
  // A function from foreign code. What the program calls it with is passed as any other value, and
  // what it returns is checked.
  const fromForeignFunction = (border, shape, run) =>
    (...values) => {
      const handlers = values[shape.parameters.length];
      return callForeign(border, shape, run, values, handlers, "gave a function that returned");
    };
  // A function of the program that foreign code gets. What foreign code calls it with is checked.
  const toForeignFunction = (border, shape, run, passing) =>
    called((...values) => {
      const taken = shape.parameters.map((parameter, position) => {
        const value = takeValue(border, parameter, values[position], "called a function with");
        back();
        return value;
      });
      try {
        return give(border, shape.result, run(...taken, handlersFor(passing, passing.handlers)), passing);
      } catch (error) {
        if (error instanceof Stop && passing.isRunning) passing.escaped = error;
        throw error;
      }
    });
  // The handlers that a function that foreign code calls gets (FFI-27). A handler of the runtime
  // stays; one of a `handle` of the program answers only while the call that passed the function
  // runs. Foreign code cannot wait for an operation, so a real handler that can wait is replaced by
  // one that blocks, and an operation that still waits is a panic.
  const handlersFor = (passing, handlers) => {
    if (handlers === undefined || handlers === null) return handlers;
    return new Proxy(handlers, {
      get: (all, key) => {
        const found = all[key];
        if (typeof found !== "object" || found === null) return found;
        // A mark leads to the handlers of a caller.
        if (typeof key === "symbol") return handlersFor(passing, found);
        return handlerFor(passing, key, found);
      },
    });
  };
  const handlerFor = (passing, key, handler) =>
    new Proxy(handler, {
      get: (operations, name) => {
        const found = operations[name];
        if (typeof found !== "function" || typeof name === "symbol") return found;
        return (...values) => {
          if (!passing.isRunning && !handler[lasting]) {
            panic(`\`${key}\` has no handler: foreign code called a function after \`${passing.name}\` returned, and the handlers of the program around that call answer only while it runs`);
          }
          const operation = (handler[blocking] ?? handler)[name];
          if (operation[waits] !== true) return operation(...values);
          const step = operation(...values).next();
          if (!step.done) panic(`\`${key}.${name}\` waits, which a function that foreign code calls cannot do`);
          return step.value;
        };
      },
    });

  Object.assign(exported, {
    back,
    called,
    foreign: shapes,
  });

  // part: console needs: core
  // The standard input, which only Node has. `bytes` were read, and not used yet.
  const inputBytes = { bytes: new Uint8Array(0), isDone: false };
  const readMore = () => {
    const files = globalThis.process?.getBuiltinModule?.("node:fs");
    const part = new Uint8Array(65536);
    let count = 0;
    while (files !== undefined) {
      try {
        count = files.readSync(0, part);
        break;
      } catch (error) {
        // Windows reports the end as an error. `EAGAIN` means that nothing is there yet.
        if (error.code === "EOF") break;
        if (error.code !== "EAGAIN") throw error;
        Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10);
      }
    }
    if (count === 0) inputBytes.isDone = true;
    const all = new Uint8Array(inputBytes.bytes.length + count);
    all.set(inputBytes.bytes);
    all.set(part.subarray(0, count), inputBytes.bytes.length);
    inputBytes.bytes = all;
  };
  // Takes the first `count` bytes as text. What is not UTF-8 becomes U+FFFD.
  const takeText = (count) => {
    const text = new TextDecoder().decode(inputBytes.bytes.subarray(0, count));
    inputBytes.bytes = inputBytes.bytes.subarray(count);
    return text;
  };
  const readLine = () => {
    let end = inputBytes.bytes.indexOf(10);
    while (end < 0 && !inputBytes.isDone) {
      const from = inputBytes.bytes.length;
      readMore();
      end = inputBytes.bytes.indexOf(10, from);
    }
    if (end < 0 && inputBytes.bytes.length === 0) return { tag: "None" };
    const line = end < 0 ? takeText(inputBytes.bytes.length) : takeText(end + 1).slice(0, -1);
    return { tag: "Some", _0: line.endsWith("\r") && end >= 0 ? line.slice(0, -1) : line };
  };
  const readAll = () => {
    while (!inputBytes.isDone) readMore();
    return takeText(inputBytes.bytes.length);
  };
  Object.assign(system, {
    Console: { print, print_line: printLine, read_line: readLine, read_all: readAll },
  });

  // part: errors needs: core
  // The standard error, which is the console in a browser. `console.error` writes a line in one
  // piece.
  Object.assign(system, {
    StandardError: {
      print_line: (text) => console.error("%s", text),
      is_terminal: () => globalThis.process?.stderr?.isTTY === true,
    },
  });

  // part: input needs: console, core
  // Waiting for input on the stream of the system, without blocking the processor.
  let inputFailure = undefined;
  const inputSource = {
    started: false,
    waiters: [],
    onData: null,
    onEnd: null,
    onError: null,
  };
  const wakeInput = () => {
    const waiters = inputSource.waiters;
    inputSource.waiters = [];
    for (const wake of waiters) wake();
  };
  const appendInput = (chunk) => {
    const part = chunk instanceof Uint8Array ? chunk : Uint8Array.from(chunk);
    const all = new Uint8Array(inputBytes.bytes.length + part.length);
    all.set(inputBytes.bytes);
    all.set(part, inputBytes.bytes.length);
    inputBytes.bytes = all;
  };
  const startInput = () => {
    if (inputSource.started) return;
    const stdin = globalThis.process?.stdin;
    if (stdin === undefined) {
      inputBytes.isDone = true;
      return;
    }
    inputSource.started = true;
    if (stdin.readableEnded) {
      inputBytes.isDone = true;
      return;
    }
    inputSource.onData = (chunk) => {
      appendInput(chunk);
      wakeInput();
    };
    inputSource.onEnd = () => {
      inputBytes.isDone = true;
      wakeInput();
    };
    inputSource.onError = (error) => {
      inputFailure = error;
      inputBytes.isDone = true;
      wakeInput();
    };
    stdin.on("data", inputSource.onData);
    stdin.on("end", inputSource.onEnd);
    stdin.on("error", inputSource.onError);
  };
  const stopInput = () => {
    if (!inputSource.started) return;
    inputSource.started = false;
    const stdin = globalThis.process?.stdin;
    if (stdin !== undefined) {
      if (inputSource.onData !== null) stdin.off?.("data", inputSource.onData);
      if (inputSource.onEnd !== null) stdin.off?.("end", inputSource.onEnd);
      if (inputSource.onError !== null) stdin.off?.("error", inputSource.onError);
      stdin.pause?.();
      stdin.unref?.();
    }
    inputSource.onData = null;
    inputSource.onEnd = null;
    inputSource.onError = null;
    wakeInput();
  };
  const waitInput = () => new Promise((resolve) => inputSource.waiters.push(resolve));
  const lineText = (end) => {
    if (end < 0 && inputBytes.bytes.length === 0) return { tag: "None" };
    const line = end < 0 ? takeText(inputBytes.bytes.length) : takeText(end + 1).slice(0, -1);
    return {
      tag: "Some",
      _0: line.endsWith("\r") && end >= 0 ? line.slice(0, -1) : line,
    };
  };
  const readLineWaiting = waiting(function* () {
    while (true) {
      const end = inputBytes.bytes.indexOf(10);
      if (end >= 0) return lineText(end);
      if (inputFailure !== undefined) throw inputFailure;
      if (inputBytes.isDone) return lineText(-1);
      startInput();
      if (inputBytes.isDone || inputFailure !== undefined) continue;
      yield new PromiseWait(waitInput());
    }
  });
  const readAllWaiting = waiting(function* () {
    startInput();
    while (!inputBytes.isDone) {
      if (inputFailure !== undefined) throw inputFailure;
      yield new PromiseWait(waitInput());
    }
    if (inputFailure !== undefined) throw inputFailure;
    return takeText(inputBytes.bytes.length);
  });
  const systemConsoleWaiting = {
    print,
    print_line: printLine,
    read_line: readLineWaiting,
    read_all: readAllWaiting,
  };

  Object.assign(systemWaiting, {
    Console: systemConsoleWaiting,
  });
  systemConsoleWaiting[blocking] = system.Console;
  closers.push(stopInput);

  // part: files needs: core, text
  // The file system, which only Node has. An open file has a number, so that a closed file is
  // always noticed. `bytes` were read for `read_line`, and not used yet.
  // `position` is where the system reads or writes next, and `undefined` if it writes at the end.
  const openFiles = new Map();
  let lastFile = 0;
  const fileProblems = {
    ENOENT: "NotFound",
    ENOTDIR: "NotFound",
    EACCES: "NotAllowed",
    EPERM: "NotAllowed",
    EBADF: "NotAllowed",
    EISDIR: "IsFolder",
    EEXIST: "Exists",
  };
  const fileError = (path, problem) => ({ tag: "Err", _0: { path, problem } });
  // Runs something with the file system, and answers as an operation that can fail does.
  const withFiles = (path, run) => {
    const files = globalThis.process?.getBuiltinModule?.("node:fs");
    if (files === undefined) return fileError(path, { tag: "Other", _0: "there are no files here" });
    try {
      return run(files);
    } catch (error) {
      if (error instanceof Panic || typeof error.code !== "string") throw error;
      const tag = fileProblems[error.code];
      return fileError(path, tag === undefined ? { tag: "Other", _0: error.message } : { tag });
    }
  };
  const withFile = (opened, run) => {
    const file = openFiles.get(opened.number);
    if (file === undefined) panic("the file was closed");
    return withFiles(file.path, (files) => run(file, files));
  };
  const fileFlags = { Read: "r", Write: "w", Append: "a", CreateNew: "wx" };
  const openFile = (path, mode) =>
    withFiles(path, (files) => {
      const handle = files.openSync(path, fileFlags[mode.tag], 0o600);
      if (files.fstatSync(handle).isDirectory()) {
        files.closeSync(handle);
        return fileError(path, { tag: "IsFolder" });
      }
      lastFile = newNumber(lastFile, openFiles);
      const position = mode.tag === "Append" ? undefined : 0;
      const canRead = mode.tag === "Read";
      openFiles.set(lastFile, { handle, path, canRead, position, bytes: new Uint8Array(0) });
      return ok({ number: lastFile });
    });
  // Reads up to `count` bytes from the system into the bytes that wait. Returns how many came.
  const fillFile = (file, files, count) => {
    if (!file.canRead) throw Object.assign(new Error(), { code: "EBADF" });
    const part = new Uint8Array(Math.min(count, 1048576));
    const found = files.readSync(file.handle, part, 0, part.length, file.position);
    file.position += found;
    const all = new Uint8Array(file.bytes.length + found);
    all.set(file.bytes);
    all.set(part.subarray(0, found), file.bytes.length);
    file.bytes = all;
    return found;
  };
  const takeBytes = (file, count) => {
    const bytes = file.bytes.subarray(0, count);
    file.bytes = file.bytes.subarray(count);
    return bytes;
  };
  const readFile = (opened, count) =>
    withFile(opened, (file, files) => {
      if (file.bytes.length === 0 && count > 0) fillFile(file, files, count);
      return ok(Array.from(takeBytes(file, count)));
    });
  const readFileLine = (opened) =>
    withFile(opened, (file, files) => {
      let end = file.bytes.indexOf(10);
      while (end < 0) {
        const from = file.bytes.length;
        if (fillFile(file, files, 65536) === 0) break;
        end = file.bytes.indexOf(10, from);
      }
      if (end < 0 && file.bytes.length === 0) return ok({ tag: "None" });
      let line = takeBytes(file, end < 0 ? file.bytes.length : end + 1);
      if (end >= 0) line = line.subarray(0, line.at(-2) === 13 ? -2 : -1);
      try {
        const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(line);
        return ok({ tag: "Some", _0: text });
      } catch {
        return fileError(file.path, { tag: "NotText" });
      }
    });
  const writeFile = (opened, bytes) =>
    withFile(opened, (file, files) => {
      if (file.canRead) throw Object.assign(new Error(), { code: "EBADF" });
      const all = Uint8Array.from(bytes);
      let written = 0;
      while (written < all.length) {
        const count = files.writeSync(file.handle, all, written, all.length - written, file.position);
        written += count;
        if (file.position !== undefined) file.position += count;
      }
      return ok(undefined);
    });
  const seekFile = (opened, position) =>
    withFile(opened, (file) => {
      file.bytes = new Uint8Array(0);
      if (file.position !== undefined) file.position = Number(position);
      return ok(undefined);
    });
  const closeFile = (opened) => {
    const file = openFiles.get(opened.number);
    if (file === undefined) panic("the file was closed");
    openFiles.delete(opened.number);
    // A file that cannot be closed is a problem of the system, which a program cannot handle.
    globalThis.process.getBuiltinModule("node:fs").closeSync(file.handle);
  };
  const fileInfo = (path) =>
    withFiles(path, (files) => {
      const found = files.statSync(path);
      const link = files.lstatSync(path);
      const changed = BigInt(Math.floor(found.mtimeMs));
      return ok({
        size: BigInt(found.size),
        changed,
        is_folder: found.isDirectory(),
        is_file: found.isFile(),
        is_link: link.isSymbolicLink(),
      });
    });
  const removeFile = (path) =>
    withFiles(path, (files) => {
      if (files.lstatSync(path).isDirectory()) files.rmdirSync(path);
      else files.unlinkSync(path);
      return ok(undefined);
    });
  const systemFiles = {
    open: openFile,
    read: readFile,
    read_line: readFileLine,
    write: writeFile,
    seek: seekFile,
    close: closeFile,
    info: fileInfo,
    list: (path) =>
      withFiles(path, (files) => {
        if (!files.statSync(path).isDirectory()) {
          return fileError(path, { tag: "Other", _0: "it is not a folder" });
        }
        return ok(files.readdirSync(path).sort(compareText));
      }),
    create_folder: (path) =>
      withFiles(path, (files) => ok(void files.mkdirSync(path, { recursive: true }))),
    rename: (from, to) => withFiles(from, (files) => ok(void files.renameSync(from, to))),
    remove: removeFile,
  };

  // The same file system with operations that wait for promises, so other tasks run meanwhile.
  const filePromises = () => globalThis.process?.getBuiltinModule?.("node:fs/promises");
  let filesClosing = false;
  const closeOpenFiles = () => {
    filesClosing = true;
    for (const [id, file] of [...openFiles]) {
      if (!file.isAsync) continue;
      openFiles.delete(id);
      const closing = file.handle.close();
      if (closing !== undefined && typeof closing.catch === "function") closing.catch(() => {});
    }
  };
  const fileOperation = async (path, run) => {
    const files = filePromises();
    if (files === undefined) {
      return fileError(path, { tag: "Other", _0: "there are no files here" });
    }
    try {
      return await run(files);
    } catch (error) {
      if (error instanceof Panic || typeof error.code !== "string") throw error;
      const tag = fileProblems[error.code];
      return fileError(path, tag === undefined ? { tag: "Other", _0: error.message } : { tag });
    }
  };
  const withFileOperation = (opened, run) => {
    const file = openFiles.get(opened.number);
    if (file === undefined) panic("the file was closed");
    return fileOperation(file.path, (files) => run(file, files));
  };
  const waitForFile = (promise) => new PromiseWait(promise, undefined, true);
  const fillFileAsync = async (file, count) => {
    if (!file.canRead) throw Object.assign(new Error(), { code: "EBADF" });
    const part = new Uint8Array(Math.min(count, 1048576));
    const { bytesRead } = await file.handle.read(part, 0, part.length, file.position);
    file.position += bytesRead;
    const all = new Uint8Array(file.bytes.length + bytesRead);
    all.set(file.bytes);
    all.set(part.subarray(0, bytesRead), file.bytes.length);
    file.bytes = all;
    return bytesRead;
  };
  const openFileWaiting = waiting(function* (path, mode) {
    return yield waitForFile(
      fileOperation(path, async (files) => {
        const handle = await files.open(path, fileFlags[mode.tag], 0o600);
        let info;
        try {
          info = await handle.stat();
        } catch (error) {
          await handle.close().catch(() => {});
          throw error;
        }
        if (info.isDirectory()) {
          await handle.close();
          return fileError(path, { tag: "IsFolder" });
        }
        if (filesClosing) {
          await handle.close();
          return fileError(path, { tag: "Other", _0: "the program ended" });
        }
        lastFile = newNumber(lastFile, openFiles);
        const position = mode.tag === "Append" ? undefined : 0;
        const canRead = mode.tag === "Read";
        openFiles.set(lastFile, {
          handle,
          path,
          canRead,
          position,
          bytes: new Uint8Array(0),
          isAsync: true,
        });
        return ok({ number: lastFile });
      }),
    );
  });
  const readFileWaiting = waiting(function* (opened, count) {
    return yield waitForFile(
      withFileOperation(opened, async (file) => {
        if (file.bytes.length === 0 && count > 0) await fillFileAsync(file, count);
        return ok(Array.from(takeBytes(file, count)));
      }),
    );
  });
  const readFileLineWaiting = waiting(function* (opened) {
    return yield waitForFile(
      withFileOperation(opened, async (file) => {
        let end = file.bytes.indexOf(10);
        while (end < 0) {
          const from = file.bytes.length;
          if ((await fillFileAsync(file, 65536)) === 0) break;
          end = file.bytes.indexOf(10, from);
        }
        if (end < 0 && file.bytes.length === 0) return ok({ tag: "None" });
        let line = takeBytes(file, end < 0 ? file.bytes.length : end + 1);
        if (end >= 0) line = line.subarray(0, line.at(-2) === 13 ? -2 : -1);
        try {
          const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(line);
          return ok({ tag: "Some", _0: text });
        } catch {
          return fileError(file.path, { tag: "NotText" });
        }
      }),
    );
  });
  const writeFileWaiting = waiting(function* (opened, bytes) {
    return yield waitForFile(
      withFileOperation(opened, async (file) => {
        if (file.canRead) throw Object.assign(new Error(), { code: "EBADF" });
        const all = Uint8Array.from(bytes);
        let written = 0;
        while (written < all.length) {
          const position = file.position === undefined ? null : file.position;
          const result = await file.handle.write(all, written, all.length - written, position);
          written += result.bytesWritten;
          if (file.position !== undefined) file.position += result.bytesWritten;
        }
        return ok(undefined);
      }),
    );
  });
  const seekFileWaiting = waiting(function* (opened, position) {
    return yield waitForFile(
      withFileOperation(opened, async (file) => {
        file.bytes = new Uint8Array(0);
        if (file.position !== undefined) file.position = Number(position);
        return ok(undefined);
      }),
    );
  });
  const closeFileWaiting = waiting(function* (opened) {
    return yield waitForFile(
      (async () => {
        const file = openFiles.get(opened.number);
        if (file === undefined) panic("the file was closed");
        openFiles.delete(opened.number);
        if (file.isAsync) await file.handle.close();
        else globalThis.process.getBuiltinModule("node:fs").closeSync(file.handle);
      })(),
    );
  });
  const fileInfoWaiting = waiting(function* (path) {
    return yield waitForFile(
      fileOperation(path, async (files) => {
        const found = await files.stat(path);
        const link = await files.lstat(path);
        const changed = BigInt(Math.floor(found.mtimeMs));
        return ok({
          size: BigInt(found.size),
          changed,
          is_folder: found.isDirectory(),
          is_file: found.isFile(),
          is_link: link.isSymbolicLink(),
        });
      }),
    );
  });
  const fileListWaiting = waiting(function* (path) {
    return yield waitForFile(
      fileOperation(path, async (files) => {
        if (!(await files.stat(path)).isDirectory()) {
          return fileError(path, { tag: "Other", _0: "it is not a folder" });
        }
        return ok((await files.readdir(path)).sort(compareText));
      }),
    );
  });
  const createFolderWaiting = waiting(function* (path) {
    return yield waitForFile(
      fileOperation(path, async (files) => {
        await files.mkdir(path, { recursive: true });
        return ok(undefined);
      }),
    );
  });
  const renameWaiting = waiting(function* (from, to) {
    return yield waitForFile(
      fileOperation(from, async (files) => {
        await files.rename(from, to);
        return ok(undefined);
      }),
    );
  });
  const removeWaiting = waiting(function* (path) {
    return yield waitForFile(
      fileOperation(path, async (files) => {
        if ((await files.lstat(path)).isDirectory()) await files.rmdir(path);
        else await files.rm(path);
        return ok(undefined);
      }),
    );
  });
  const systemFilesWaiting = {
    open: openFileWaiting,
    read: readFileWaiting,
    read_line: readFileLineWaiting,
    write: writeFileWaiting,
    seek: seekFileWaiting,
    close: closeFileWaiting,
    info: fileInfoWaiting,
    list: fileListWaiting,
    create_folder: createFolderWaiting,
    rename: renameWaiting,
    remove: removeWaiting,
  };

  Object.assign(system, {
    Files: systemFiles,
  });
  Object.assign(systemWaiting, {
    Files: systemFilesWaiting,
  });
  systemFilesWaiting[blocking] = system.Files;
  closers.push(closeOpenFiles);

  // part: http needs: core
  // The web client, which uses the `fetch` of the platform. A stream is a request whose answer is
  // read in parts. An open stream has a number, like a file.
  const openStreams = new Map();
  let lastStream = 0;
  // The requests of servers that wait for an answer, by number. A request in parts has a stream
  // with the same number for its body.
  const openAsked = new Map();
  const newStreamNumber = () => {
    let number = newNumber(lastStream, openStreams);
    while (openAsked.has(number)) number = newNumber(number, openStreams);
    return number;
  };
  const httpError = (url, problem) => ({ tag: "Err", _0: { url, problem } });
  const systemMessage = (error) => {
    const cause = error?.cause;
    if (typeof cause?.message === "string" && cause.message !== "") return cause.message;
    if (typeof error?.message === "string" && error.message !== "") return error.message;
    return "the request failed";
  };
  // Whether the server wants another certificate of the client, from an alert of TLS.
  const aboutCertificate = (error) => {
    const code = String(error?.cause?.code ?? error?.code);
    if (code.endsWith("ALERT_CERTIFICATE_REQUIRED")) {
      return "the server asks for a certificate of the client";
    }
    const refused = /ALERT_(ACCESS_DENIED|UNKNOWN_CA|\w*CERTIFICATE)/.test(code);
    return refused ? "the server did not accept the certificate of the client" : null;
  };
  // What went wrong with a request, from the code that the platform gives. A browser gives none.
  const httpProblem = (error) => {
    const cause = error?.cause;
    const first = cause?.errors?.[0];
    const message =
      typeof first?.message === "string" && first.message !== ""
        ? first.message
        : systemMessage(error);
    switch (cause?.code ?? error?.code) {
      case "ECONNREFUSED":
        return { tag: "Refused", _0: message };
      case "ENOTFOUND":
      case "EAI_AGAIN":
      case "EAI_NONAME":
      case "EAI_NODATA":
        return { tag: "NameNotFound", _0: message };
      case "ETIMEDOUT":
      case "UND_ERR_CONNECT_TIMEOUT":
      case "UND_ERR_HEADERS_TIMEOUT":
      case "UND_ERR_BODY_TIMEOUT":
        return { tag: "TimedOut", _0: message };
      case "ECONNRESET":
      case "EPIPE":
      case "UND_ERR_SOCKET":
      case "UND_ERR_CLOSED":
        return { tag: "Closed", _0: message };
      default:
        return { tag: "NoAnswer", _0: `no answer came (${aboutCertificate(error) ?? message})` };
    }
  };
  // A URL with `http` or `https`. In a browser, one without a scheme is relative to the page, as
  // for `fetch`; elsewhere there is no page, so it cannot be read.
  const httpUrl = (text) => {
    const page = globalThis.location?.href;
    try {
      const parsed = new URL(text, typeof page === "string" ? page : undefined);
      return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed.href : null;
    } catch {
      return null;
    }
  };
  const stopStream = (stream) => {
    if (stream.owner !== null && stream.owner.streams !== null) {
      stream.owner.streams.delete(stream);
    }
    const wasEnded = stream.ended;
    stream.closed = true;
    stream.ended = true;
    stream.buffered = new Uint8Array(0);
    if (!wasEnded) {
      stream.controller.abort();
      if (stream.reader !== null) {
        const canceling = stream.reader.cancel();
        if (canceling !== undefined && typeof canceling.catch === "function") {
          canceling.catch(() => {});
        }
      }
    }
  };
  const abortTaskStreams = (task) => {
    if (task.streams === null) return;
    const streams = [...task.streams];
    task.streams = null;
    for (const stream of streams) stopStream(stream);
  };
  const abortAllStreams = () => {
    for (const stream of openStreams.values()) stopStream(stream);
    openStreams.clear();
  };
  const takeBuffered = (stream, count) => {
    const part = stream.buffered.subarray(0, count);
    stream.buffered = stream.buffered.subarray(count);
    return ok(Array.from(part));
  };
  const openStream = waiting(function* (request) {
    return yield* sendRequest(request, {});
  });
  // Whether `fetch` can send these headers. Its message about one that it cannot send has the value
  // of the header, which can be a secret.
  const canSend = (headers) => {
    try {
      return new globalThis.Headers(headers) !== null;
    } catch {
      return false;
    }
  };
  // Sends a request with `fetch`, and more options for it.
  function* sendRequest(request, more) {
    const url = request.url;
    const target = httpUrl(url);
    if (target === null) return httpError(url, { tag: "BadUrl" });
    if (typeof globalThis.fetch !== "function") {
      return httpError(url, {
        tag: "NoAnswer",
        _0: "no answer came, because there is no fetch on this platform",
      });
    }
    const controller = new globalThis.AbortController();
    const method = request.method.tag.toUpperCase();
    const headers = request.headers.map((header) => [header.name, header.value]);
    const has = (name) => request.headers.some((header) => header.name.toLowerCase() === name);
    if (!has("accept-encoding")) headers.push(["accept-encoding", "gzip, deflate, br, zstd"]);
    if (!has("user-agent")) headers.push(["user-agent", "asterion"]);
    if (!canSend(headers)) {
      return httpError(url, {
        tag: "NoAnswer",
        _0: "no answer came (the request is not valid)",
      });
    }
    const options = {
      method,
      headers,
      redirect: request.follows_redirects ? "follow" : "manual",
      signal: controller.signal,
      ...more,
    };
    if (request.body.length > 0 && method !== "GET" && method !== "HEAD") {
      options.body = Uint8Array.from(request.body);
    }
    let response;
    try {
      response = yield new PromiseWait(globalThis.fetch(target, options), () => controller.abort());
    } catch (error) {
      return httpError(url, httpProblem(error));
    }
    return answerStream(response, controller, url);
  }
  // Keeps the answer of `fetch` as an open stream of the current task, whose body is read later.
  const answerStream = (response, controller, url) => {
    // An answer that points to another address, which a browser does not let a page see.
    if (response.type === "opaqueredirect") {
      const message = "no answer came, because it points to another address";
      return httpError(url, { tag: "NoAnswer", _0: message });
    }
    lastStream = newStreamNumber();
    const number = lastStream;
    const headers = [];
    response.headers.forEach((value, name) => headers.push({ name, value }));
    const body = response.body;
    const owner = currentTask;
    const state = {
      number,
      owner,
      closed: false,
      controller,
      reader: body === null ? null : body.getReader(),
      status: response.status,
      headers,
      url,
      buffered: new Uint8Array(0),
      ended: body === null,
    };
    if (owner !== null) {
      if (owner.streams === null) owner.streams = new Set();
      owner.streams.add(state);
    }
    openStreams.set(number, state);
    return ok({ number, status: response.status, headers });
  };
  const readStream = waiting(function* (stream, count) {
    const state = openStreams.get(stream.number);
    if (state === undefined && openAsked.has(stream.number)) {
      panic("the body of this request was read whole: `serve_in_parts` gives it in parts");
    }
    if (state === undefined || state.closed) panic("the stream was closed");
    if (count === 0) return ok([]);
    if (state.buffered.length > 0) return takeBuffered(state, count);
    if (state.ended) return ok([]);
    if (state.reader === null && state.lazy !== undefined) state.reader = state.lazy();
    while (true) {
      let step;
      try {
        step = yield new PromiseWait(state.reader.read(), () => state.controller.abort());
      } catch (error) {
        state.ended = true;
        return httpError(state.url, httpProblem(error));
      }
      if (step.done) {
        state.ended = true;
        return ok([]);
      }
      const chunk = step.value;
      if (chunk.length === 0) continue;
      if (chunk.length <= count) return ok(Array.from(chunk));
      state.buffered = chunk.slice(count);
      return ok(Array.from(chunk.subarray(0, count)));
    }
  });
  const closeStream = (stream) => {
    const state = openStreams.get(stream.number);
    if (state === undefined) panic("the stream was closed");
    openStreams.delete(stream.number);
    stopStream(state);
  };
  // Bytes that a reader of a stream read and gave back, as `std/remote` gives back what came after
  // an event (PRG-24), by the value of the stream, which a handler of `Http` may have made too.
  const keptBytes = new WeakMap();
  const httpKept = (stream) => {
    const kept = keptBytes.get(stream);
    if (kept === undefined) return [];
    keptBytes.delete(stream);
    return kept;
  };
  const httpKeep = (stream, bytes) => {
    if (bytes.length === 0) keptBytes.delete(stream);
    else keptBytes.set(stream, bytes.slice());
  };
  Object.assign(exported, {
    http_kept: httpKept,
    http_keep: httpKeep,
  });
  const systemHttp = {
    open: openStream,
    read: readStream,
    close: closeStream,
  };
  Object.assign(system, {
    Http: systemHttp,
  });
  closers.push(abortAllStreams);
  taskClosers.push(abortTaskStreams);

  // part: addresses
  const netMessage = (error) => {
    if (typeof error?.message === "string" && error.message !== "") return error.message;
    return "the network operation failed";
  };
  const netAddressText = (host, port) =>
    host.includes(":") ? `[${host}]:${port}` : `${host}:${port}`;
  const parseNetAddress = (text) => {
    let host;
    let port;
    if (text.startsWith("[")) {
      const end = text.indexOf("]");
      if (end < 0 || text[end + 1] !== ":") return null;
      host = text.slice(1, end);
      port = text.slice(end + 2);
    } else {
      const colon = text.indexOf(":");
      if (colon <= 0 || text.indexOf(":", colon + 1) >= 0) return null;
      host = text.slice(0, colon);
      port = text.slice(colon + 1);
    }
    if (host === "" || !/^[0-9]+$/.test(port)) return null;
    const value = Number(port);
    if (!Number.isSafeInteger(value) || value < 0 || value > 65535) return null;
    return { host, port: value };
  };

  // part: keys
  // Certificates and keys in PEM files, of a server and of a client that presents a certificate.
  // What is in the files, with the roots of the certificates of clients, or `null` for a file that
  // cannot be read.
  const tlsFiles = (keys, roots) => {
    const fs = globalThis.process.getBuiltinModule("node:fs");
    const read = (path) => {
      try {
        return fs.readFileSync(path);
      } catch {
        return null;
      }
    };
    const files = { cert: read(keys.certificate), key: read(keys.key) };
    if (roots !== undefined) files.ca = read(roots);
    return files;
  };
  const sameFile = (left, right) => (left === null ? right === null : right !== null && left.equals(right));
  const sameFiles = (left, right) =>
    Object.keys(left).every((name) => sameFile(left[name], right[name]));
  // Whether one of the files changed less than a second ago, so that somebody may still write it.
  const changedLately = (paths) => {
    const fs = globalThis.process.getBuiltinModule("node:fs");
    return paths.some((path) => {
      try {
        return Math.abs(Date.now() - fs.statSync(path).mtimeMs) < 1000;
      } catch {
        return false;
      }
    });
  };
  // The blocks of a PEM file, or `null` if one has no end, as in a file that is not written whole.
  const pemBlocks = (content) => {
    const blocks = [];
    let open = null;
    let last = "";
    for (const line of (content ?? "").toString("latin1").split(/[\r\n]/)) {
      last = line.trimEnd();
      const begins = last.startsWith("-----BEGIN ");
      if (begins || last.startsWith("-----END ")) {
        const label = last.slice(begins ? 11 : 9);
        if (!label.endsWith("-----") || begins !== (open === null)) return null;
        if (begins) {
          open = { label, text: "" };
        } else {
          if (label !== open.label) return null;
          blocks.push(open);
          open = null;
        }
      } else if (open !== null) {
        open.text += last;
      }
    }
    const isCut = last !== "" && "-----BEGIN ".startsWith(last);
    return open === null && !isCut ? blocks : null;
  };
  // Whether a PEM file has certificates, and all of them can be read. OpenSSL looks only at the
  // first one.
  const hasCertificates = (crypto, content) => {
    const blocks = (pemBlocks(content) ?? []).filter(({ label }) => label === "CERTIFICATE-----");
    const isReadable = ({ text }) => {
      if (!/^[A-Za-z0-9+/]+={0,2}$/.test(text)) return false;
      const bytes = globalThis.Buffer.from(text, "base64");
      try {
        return new crypto.X509Certificate(bytes).raw.length === bytes.length;
      } catch {
        return false;
      }
    };
    return blocks.length > 0 && blocks.every(isReadable);
  };
  // The certificates and the key in the files, or the problem with them.
  const tlsKeys = (keys, files, roots) => {
    const crypto = globalThis.process?.getBuiltinModule?.("node:crypto");
    const unreadable = (what, path) => ({
      problem: { tag: "NoAnswer", _0: `the ${what} \`${path}\` cannot be read` },
    });
    const { cert, key } = files;
    if (!hasCertificates(crypto, cert)) return unreadable("certificate", keys.certificate);
    if (pemBlocks(key) === null) return unreadable("key", keys.key);
    let privateKey;
    try {
      privateKey = crypto.createPrivateKey(key);
    } catch {
      return unreadable("key", keys.key);
    }
    if (!new crypto.X509Certificate(cert).checkPrivateKey(privateKey)) {
      const message = `the key \`${keys.key}\` does not belong to the certificate \`${keys.certificate}\``;
      return { problem: { tag: "NoAnswer", _0: message } };
    }
    if (roots !== undefined && !hasCertificates(crypto, files.ca)) {
      return unreadable("certificate", roots);
    }
    const read = roots === undefined ? { cert, key } : { cert, key, ca: files.ca };
    try {
      globalThis.process.getBuiltinModule("node:tls").createSecureContext(read);
    } catch {
      return unreadable("certificate", keys.certificate);
    }
    return read;
  };

  // part: certificates needs: core, http, keys
  // Requests that present a certificate of the client (PRG-16). `fetch` of Node takes the
  // connections for a request from a dispatcher; the class of the one that it uses anyway makes
  // one with a certificate. A certificate is read for each request, and its connections are kept
  // while its files stay the same.
  const certificateAgents = new Map();
  const usualDispatcher = () => {
    // The first use of a class of `fetch` makes the dispatcher.
    new globalThis.Headers();
    return (
      globalThis[Symbol.for("undici.globalDispatcher.2")] ??
      globalThis[Symbol.for("undici.globalDispatcher.1")]
    );
  };
  const certificateAgent = (keys) => {
    const files = tlsFiles(keys);
    const name = JSON.stringify([keys.certificate, keys.key]);
    const kept = certificateAgents.get(name);
    if (kept !== undefined && sameFiles(files, kept.files)) return kept;
    const read = tlsKeys(keys, files);
    if (read.problem !== undefined) return read;
    const Agent = usualDispatcher().constructor;
    const made = { files, agent: new Agent({ connect: read }) };
    certificateAgents.set(name, made);
    kept?.agent.close();
    return made;
  };
  const systemHttpsClient = {
    open: waiting(function* (request, keys) {
      const target = httpUrl(request.url);
      if (target === null || !target.startsWith("https:")) return yield* sendRequest(request, {});
      if (globalThis.process?.getBuiltinModule === undefined) {
        return httpError(request.url, { tag: "NotAllowed" });
      }
      const found = certificateAgent(keys);
      if (found.problem !== undefined) return httpError(request.url, found.problem);
      // An answer that points to another server is followed without the certificate.
      const { origin } = new URL(target);
      const dispatch = (options, handler) => {
        const chosen = String(options.origin) === origin ? found.agent : usualDispatcher();
        return chosen.dispatch(options, handler);
      };
      return yield* sendRequest(request, { dispatcher: { dispatch } });
    }),
  };
  Object.assign(system, {
    HttpsClient: systemHttpsClient,
  });
  closers.push(() => {
    for (const { agent } of certificateAgents.values()) agent.destroy();
    certificateAgents.clear();
  });

  // part: server needs: addresses, core, http, keys, tasks
  // The web server, which only Node has. A server keeps requests that are complete while nobody
  // waits for them, in the order in which they were. Each request body is read whole, at most 16 MB; a larger one is answered
  // with 413 without reaching the program.
  const MAX_REQUEST_BODY = 16 * 1024 * 1024;
  const openServers = new Map();
  // Whether a request of a server in parts has a body that has not all come, which an answer then
  // leaves unread: the connection closes after the answer instead of reading the rest.
  const bodyIsLeft = (entry) =>
    entry.parts && !entry.bodyEnded && !entry.req.complete && entry.req.httpVersionMajor !== 2;
  let lastServer = 0;
  const httpModule = () => globalThis.process?.getBuiltinModule?.("node:http");
  const httpListenProblem = (error) => {
    const code = error?.code;
    if (code === "EADDRINUSE") return { tag: "InUse" };
    if (code === "EACCES" || code === "EPERM") return { tag: "NotAllowed" };
    if (
      code === "ENOTFOUND" ||
      code === "EAI_AGAIN" ||
      code === "EAI_NONAME" ||
      code === "EINVAL" ||
      code === "EADDRNOTAVAIL"
    ) {
      return { tag: "BadUrl" };
    }
    return { tag: "NoAnswer", _0: netMessage(error) };
  };
  const httpMethod = (name) => {
    switch ((name ?? "GET").toUpperCase()) {
      case "GET":
        return { tag: "Get" };
      case "HEAD":
        return { tag: "Head" };
      case "POST":
        return { tag: "Post" };
      case "PUT":
        return { tag: "Put" };
      case "PATCH":
        return { tag: "Patch" };
      case "DELETE":
        return { tag: "Delete" };
      case "OPTIONS":
        return { tag: "Options" };
      default:
        return null;
    }
  };
  const httpHeaders = (raw) => {
    const headers = [];
    if (!Array.isArray(raw)) return headers;
    for (let at = 0; at + 1 < raw.length; at += 2) {
      headers.push({ name: raw[at], value: raw[at + 1] });
    }
    return headers;
  };
  // A request of HTTP/2 has its method, path, and host in headers whose names begin with `:`. The
  // program sees the host as the header `host`, as over HTTP/1.1, and not the others.
  const requestHeaders = (req) => {
    const headers = httpHeaders(req.rawHeaders);
    if (req.httpVersionMajor !== 2) return headers;
    const plain = headers.filter((header) => !String(header.name).startsWith(":"));
    const authority = req.headers[":authority"];
    if (authority !== undefined && req.headers.host === undefined) {
      plain.unshift({ name: "host", value: authority });
    }
    return plain;
  };
  const httpFrom = (socket) => {
    const host = socket?.remoteAddress ?? "unknown";
    return socket?.remotePort === undefined ? host : netAddressText(host, socket.remotePort);
  };
  const hasCertificate = (socket) => socket.getPeerCertificate().raw !== undefined;
  // The common name in the certificate that a client presented and that was accepted, if it has
  // exactly one. Node gives several as an array.
  const clientName = (server, socket) => {
    if (!server.asksClients || !socket.authorized) return NONE;
    const name = socket.getPeerCertificate().subject?.CN;
    const isName = typeof name === "string" && name !== "" && !name.includes("\0");
    return isName ? { tag: "Some", _0: name } : NONE;
  };
  const flattenChunks = (chunks, total) => {
    const all = new Array(total);
    let at = 0;
    for (const chunk of chunks) {
      for (let position = 0; position < chunk.length; position += 1) {
        all[at] = chunk[position];
        at += 1;
      }
    }
    return all;
  };
  const wakeServer = (server) => {
    const waiters = server.waiters;
    server.waiters = [];
    for (const waiter of waiters) {
      if (!waiter.done) {
        waiter.done = true;
        waiter.resolve();
      }
    }
  };
  const dropEntry = (entry) => {
    if (entry.complete) return;
    entry.dropped = true;
    entry.skipped = true;
    entry.complete = true;
    entry.chunks = [];
  };
  const stopServerState = (server) => {
    if (server.closed) return;
    server.closed = true;
    openServers.delete(server.number);
    server.queue = [];
    for (const asked of openAsked.values()) {
      if (asked.server === server) asked.entry.dropped = true;
    }
    wakeServer(server);
    server.dropWaiting();
    for (const socket of [...server.sockets]) socket.destroy();
    server.sockets.clear();
    try {
      if (server.server.listening) server.server.close();
    } catch {
      // The server has already stopped listening.
    }
    try {
      server.server.closeAllConnections?.();
    } catch {
      // Older Node versions close connections with the sockets above.
    }
  };
  const closeOpenHttp = () => {
    for (const server of [...openServers.values()]) stopServerState(server);
    openServers.clear();
  };
  // How long a client may take for the head of a request, and how long it may send nothing of a
  // body that the server waits for.
  const WAITING_FOR_A_HEAD = 5000;
  const WAITING_FOR_A_BODY = 10000;
  // The code of HTTP/2 for a stream that is not needed anymore.
  const CANCEL = 8;
  // Ends a request whose client sends nothing: its connection, or over HTTP/2 only its stream.
  const cutOff = (req) => {
    if (req.httpVersionMajor === 2) req.stream.close(CANCEL);
    else req.destroy();
  };
  // Cuts off a request whose body the server reads, or lets go, when nothing of it comes.
  const watchBody = (req) => {
    const { headers } = req;
    const isPlain = req.httpVersionMajor !== 2;
    if (isPlain && !("content-length" in headers || "transfer-encoding" in headers)) return;
    const timer = setTimeout(cutOff, WAITING_FOR_A_BODY, req);
    const stop = () => clearTimeout(timer);
    req.on("data", () => timer.refresh());
    req.on("end", stop);
    req.on("close", stop);
  };
  const requestArrived = (server, req, res) => {
    req.on("error", () => {});
    res.on("error", () => {});
    const method = httpMethod(req.method);
    if (method === null || !server.parts) watchBody(req);
    if (method === null) {
      if (!res.writableEnded && !res.destroyed) {
        try {
          res.writeHead(501, { "content-length": "0" });
          res.end();
        } catch {
          res.destroy();
        }
      }
      try {
        req.resume();
      } catch {
        // The request is already gone.
      }
      return;
    }
    const entry = {
      from: httpFrom(req.socket),
      client: clientName(server, req.socket),
      request: {
        method,
        url: req.url ?? "/",
        headers: requestHeaders(req),
        body: [],
        follows_redirects: true,
      },
      chunks: [],
      total: 0,
      complete: false,
      skipped: false,
      dropped: false,
      answered: false,
      res,
      req,
      parts: server.parts,
      bodyEnded: false,
      task: null,
    };
    const settle = () => {
      if (entry.complete) return;
      entry.complete = true;
      if (!entry.dropped) entry.request.body = flattenChunks(entry.chunks, entry.total);
      entry.chunks = [];
      server.queue.push(entry);
      wakeServer(server);
    };
    const skip = (status) => {
      if (entry.skipped) return;
      entry.skipped = true;
      entry.complete = true;
      entry.chunks = [];
      if (!entry.dropped && !res.writableEnded && !res.destroyed) {
        try {
          res.writeHead(status, { "content-length": "0" });
          res.end();
        } catch {
          res.destroy();
        }
      }
      try {
        req.resume();
      } catch {
        // The request is already gone.
      }
    };
    res.on("close", () => {
      if (!res.writableFinished) cancelAskedTask(entry);
    });
    if (entry.parts) {
      entry.complete = true;
      req.pause();
      server.queue.push(entry);
      req.on("end", () => {
        entry.bodyEnded = true;
      });
      res.on("close", () => {
        if (!entry.answered && !res.writableFinished) entry.dropped = true;
      });
      wakeServer(server);
      return;
    }
    const declared = Number(req.headers["content-length"]);
    req.on("data", (chunk) => {
      if (entry.skipped || entry.dropped) return;
      const part = chunk instanceof Uint8Array ? chunk : Uint8Array.from(chunk);
      entry.total += part.length;
      if (entry.total > MAX_REQUEST_BODY) {
        skip(413);
        return;
      }
      entry.chunks.push(part);
    });
    req.on("end", settle);
    req.on("aborted", () => dropEntry(entry));
    req.on("error", () => dropEntry(entry));
    res.on("close", () => {
      if (!entry.answered && !res.writableFinished) dropEntry(entry);
    });
    if (Number.isFinite(declared) && declared > MAX_REQUEST_BODY) skip(413);
  };
  const listenHttp = waiting(function* (address) {
    return yield* listenServer(address, serverSettings(false, NONE));
  });
  // The settings of a server that the program gave none.
  const NONE = { tag: "None" };
  const serverSettings = (in_parts, tls) => ({ connections: 10000, in_parts, tls });
  const tlsOf = (keys) => ({ tag: "Some", _0: { keys, clients: { tag: "NotAsked" } } });
  // Looks at the files of a server again, at most once a second, when a connection arrives. If
  // they changed, new connections get the new keys. If those cannot be used, the server goes on
  // with the keys that it has, and says so once for each change.
  const keepKeys = (server, { keys, clients }, first) => {
    const paths = [keys.certificate, keys.key, clients._0].filter((path) => path !== undefined);
    let files = first;
    let looked = Date.now();
    server.lookAgain = () => {
      if (Date.now() - looked < 1000) return;
      looked = Date.now();
      const found = tlsFiles(keys, clients._0);
      if (sameFiles(found, files) || changedLately(paths)) return;
      files = found;
      const read = tlsKeys(keys, found, clients._0);
      if (read.problem === undefined) server.server.setSecureContext(read);
      else console.error(`error: the server goes on with the keys that it has, because ${read.problem._0}`);
    };
  };
  // A server of HTTP, or of HTTP/2 and HTTP/1.1 over TLS with `keys` (PRG-18).
  const createNodeServer = (http, read, clients) => {
    // Node would end a body that takes more than 5 minutes, also one that comes steadily.
    const times = {
      headersTimeout: WAITING_FOR_A_HEAD,
      requestTimeout: 0,
      connectionsCheckingInterval: 1000,
    };
    if (read === null) return http.createServer(times);
    const http2 = globalThis.process.getBuiltinModule("node:http2");
    return http2.createSecureServer({
      ...read,
      ...times,
      requestCert: clients.tag !== "NotAsked",
      rejectUnauthorized: clients.tag === "Required",
      allowHTTP1: true,
      handshakeTimeout: 10000,
      settings: { maxConcurrentStreams: 100 },
    });
  };
  // Closes a session of HTTP/2 on which no request was open for 5 seconds, as Node does with a
  // connection of HTTP/1.1. A client that does not close it after that hears no more.
  const UNUSED_SESSION = 5000;
  const closeUnusedSession = (session) => {
    let open = 0;
    let since = Date.now();
    let timer = null;
    const check = () => {
      const left = open > 0 ? UNUSED_SESSION : since + UNUSED_SESSION - Date.now();
      if (left > 0) {
        timer = setTimeout(check, left);
        return;
      }
      session.close();
      timer = setTimeout(() => session.destroy(), UNUSED_SESSION);
    };
    timer = setTimeout(check, UNUSED_SESSION);
    session.on("stream", (stream) => {
      open += 1;
      stream.on("close", () => {
        open -= 1;
        since = Date.now();
      });
    });
    session.on("close", () => clearTimeout(timer));
  };
  // Lets at most `most` connections of a server be open at once. More wait, without being read,
  // until one closes: Node cannot leave them in the system. One that closes while it waits is
  // forgotten.
  const limitConnections = (server, most) => {
    const nodeServer = server.server;
    const takers = nodeServer.listeners("connection");
    nodeServer.removeAllListeners("connection");
    const waiting = new Set();
    const takeWaiting = () => {
      for (const socket of waiting) {
        if (server.sockets.size >= most) return;
        waiting.delete(socket);
        if (!socket.destroyed) take(socket);
      }
    };
    const take = (socket) => {
      server.sockets.add(socket);
      server.lookAgain();
      for (const taker of takers) taker.call(nodeServer, socket);
      socket.on("close", () => {
        server.sockets.delete(socket);
        takeWaiting();
      });
    };
    nodeServer.on("connection", (socket) => {
      if (server.closed) socket.destroy();
      else if (server.sockets.size < most) take(socket);
      else {
        waiting.add(socket);
        // Node ends the program for an error that nobody listens to.
        socket.on("error", () => {});
        socket.on("close", () => waiting.delete(socket));
      }
    });
    server.dropWaiting = () => {
      for (const socket of waiting) socket.destroy();
      waiting.clear();
    };
  };
  function* listenServer(address, settings) {
    const http = httpModule();
    if (http === undefined) return httpError(address, { tag: "NotAllowed" });
    const parsed = parseNetAddress(address);
    if (parsed === null) return httpError(address, { tag: "BadUrl" });
    const tls = settings.tls.tag === "None" ? null : settings.tls._0;
    const files = tls === null ? null : tlsFiles(tls.keys, tls.clients._0);
    const read = tls === null ? null : tlsKeys(tls.keys, files, tls.clients._0);
    if (read?.problem !== undefined) return httpError(address, read.problem);
    let nodeServer = null;
    let server = null;
    let settled = false;
    let canceled = false;
    const promise = new Promise((resolve) => {
      nodeServer = createNodeServer(http, read, tls?.clients);
      server = {
        number: 0,
        address,
        server: nodeServer,
        queue: [],
        waiters: [],
        sockets: new Set(),
        closed: false,
        parts: settings.in_parts,
        dropWaiting: () => {},
        lookAgain: () => {},
        asksClients: tls !== null && tls.clients.tag !== "NotAsked",
      };
      limitConnections(server, Math.max(1, settings.connections));
      const onError = (error) => {
        if (settled) return;
        settled = true;
        if (canceled) resolve(undefined);
        else resolve(httpError(address, httpListenProblem(error)));
      };
      nodeServer.once("error", onError);
      if (read !== null) {
        keepKeys(server, tls, files);
        // Node leaves it to the server what to do with a certificate that is not accepted.
        nodeServer.prependListener("secureConnection", (socket) => {
          if (server.asksClients && !socket.authorized && hasCertificate(socket)) socket.destroy();
        });
        nodeServer.on("session", closeUnusedSession);
      }
      nodeServer.on("request", (req, res) => {
        if (server.closed) {
          res.destroy();
          return;
        }
        requestArrived(server, req, res);
      });
      nodeServer.listen({ host: parsed.host, port: parsed.port }, () => {
        if (settled) return;
        settled = true;
        nodeServer.off("error", onError);
        nodeServer.on("error", () => {});
        if (canceled) {
          if (nodeServer.listening) nodeServer.close();
          resolve(undefined);
          return;
        }
        const bound = nodeServer.address();
        const host = typeof bound === "object" && bound !== null ? bound.address : parsed.host;
        const port = typeof bound === "object" && bound !== null ? bound.port : parsed.port;
        server.address = netAddressText(host, port);
        lastServer = newNumber(lastServer, openServers);
        server.number = lastServer;
        openServers.set(server.number, server);
        resolve(ok({ number: server.number, address: server.address }));
      });
    });
    return yield new PromiseWait(promise, () => {
      canceled = true;
      if (server !== null) stopServerState(server);
    });
  }
  const nextHttp = waiting(function* (serverArg) {
    const server = openServers.get(serverArg.number);
    if (server === undefined || server.closed) panic("the server was stopped");
    while (true) {
      while (server.queue.length > 0) {
        const entry = server.queue.shift();
        if (entry.skipped || entry.dropped) continue;
        lastStream = newStreamNumber();
        const number = lastStream;
        openAsked.set(number, { number, server, entry });
        if (entry.parts) openStreams.set(number, bodyStream(number, entry));
        return ok({ number, request: entry.request, from: entry.from, client: entry.client });
      }
      if (server.closed) {
        return httpError(server.address, { tag: "NoAnswer", _0: "the server was stopped" });
      }
      const waiter = { done: false, resolve: undefined };
      const promise = new Promise((resolve) => {
        waiter.resolve = resolve;
        server.waiters.push(waiter);
      });
      yield new PromiseWait(promise, () => {
        if (!waiter.done) {
          waiter.done = true;
          const index = server.waiters.indexOf(waiter);
          if (index >= 0) server.waiters.splice(index, 1);
        }
      });
    }
  });
  const answerHttp = waiting(function* (askedArg, response) {
    const state = openAsked.get(askedArg.number);
    if (state === undefined) panic("the request was already answered");
    openAsked.delete(askedArg.number);
    const entry = state.entry;
    entry.answered = true;
    if (entry.dropped || entry.skipped || state.server.closed) return ok(undefined);
    const res = entry.res;
    if (res.writableEnded || res.destroyed) return ok(undefined);
    let hasLength = false;
    try {
      for (const header of response.headers) {
        const name = String(header.name);
        if (name.toLowerCase() === "content-length") hasLength = true;
        const previous = res.getHeader(name);
        if (previous === undefined) res.setHeader(name, header.value);
        else if (Array.isArray(previous)) res.setHeader(name, [...previous, header.value]);
        else res.setHeader(name, [previous, header.value]);
      }
      if (!hasLength) res.setHeader("Content-Length", String(response.body.length));
      res.statusCode = response.status;
      if (bodyIsLeft(entry)) res.setHeader("connection", "close");
    } catch {
      return httpError(askedArg.from, { tag: "NoAnswer", _0: "the answer could not be sent" });
    }
    let finish = () => {};
    const promise = new Promise((resolve) => {
      let done = false;
      finish = () => {
        if (done) return;
        done = true;
        resolve();
      };
      res.once("close", finish);
      try {
        res.end(Uint8Array.from(response.body), finish);
      } catch {
        finish();
      }
    });
    yield new PromiseWait(promise, () => {});
    return ok(undefined);
  });
  const stopHttp = (serverArg) => {
    const server = openServers.get(serverArg.number);
    if (server === undefined || server.closed) panic("the server was stopped");
    stopServerState(server);
  };
  const systemHttpServer = {
    listen: listenHttp,
    next: nextHttp,
    answer: answerHttp,
    stop: stopHttp,
  };
  const systemHttpsServer = {
    listen: waiting(function* (address, keys) {
      return yield* listenServer(address, serverSettings(false, tlsOf(keys)));
    }),
    listen_in_parts: waiting(function* (address, keys) {
      return yield* listenServer(address, serverSettings(true, tlsOf(keys)));
    }),
  };

  const systemHttpSetup = {
    listen: waiting(function* (address, settings) {
      return yield* listenServer(address, settings);
    }),
  };

  // The request functions that run, by their task.
  const runningRequests = new WeakMap();
  const requestOfTask = () => {
    let task = currentTask;
    while (task !== null && task !== undefined) {
      const found = runningRequests.get(task);
      if (found !== undefined) return found;
      task = task.scope?.parentTask ?? null;
    }
    return null;
  };
  // A client that went away cancels the task of its request, so its `defer` expressions run.
  const cancelAskedTask = (entry) => {
    const task = entry.task;
    if (task === null || task.state === "done") return;
    entry.task = null;
    cancelTask(task.scheduler, task);
    if (task.scheduler.onTimer !== null) task.scheduler.onTimer();
  };
  const bodyReader = (entry) => {
    const req = entry.req;
    const pending = { chunks: [], ended: entry.bodyEnded, failed: null, wake: null, timer: null };
    const forget = () => {
      clearTimeout(pending.timer);
      pending.wake = null;
    };
    const wake = () => {
      const waiter = pending.wake;
      forget();
      if (waiter !== null) waiter();
    };
    req.on("data", (chunk) => {
      pending.chunks.push(chunk);
      req.pause();
      wake();
    });
    req.on("end", () => {
      pending.ended = true;
      wake();
    });
    const gone = () => {
      if (pending.ended) return;
      pending.failed = Object.assign(new Error("the client went away"), { code: "ECONNRESET" });
      wake();
    };
    req.on("aborted", gone);
    req.on("close", gone);
    req.pause();
    return {
      read: () =>
        new Promise((resolve, reject) => {
          const attempt = () => {
            if (pending.chunks.length > 0) resolve({ done: false, value: pending.chunks.shift() });
            else if (pending.ended) resolve({ done: true, value: undefined });
            else if (pending.failed !== null) reject(pending.failed);
            else {
              pending.wake = attempt;
              pending.timer = setTimeout(cutOff, WAITING_FOR_A_BODY, req);
              req.resume();
            }
          };
          attempt();
        }),
      // A read whose wait was cancelled leaves its chunk for the next read.
      forget,
      cancel: () => {
        pending.chunks = [];
        forget();
      },
    };
  };
  const bodyStream = (number, entry) => {
    const state = {
      number,
      owner: null,
      closed: false,
      isBody: true,
      controller: null,
      reader: null,
      lazy: () => bodyReader(entry),
      status: 0,
      headers: entry.request.headers,
      url: entry.request.url,
      buffered: new Uint8Array(0),
      ended: false,
    };
    state.controller = { abort: () => state.reader?.forget() };
    return state;
  };
  const endBody = (number) => {
    const state = openStreams.get(number);
    if (state === undefined || state.isBody !== true) return;
    openStreams.delete(number);
    stopStream(state);
  };
  // A failure that a request function of a web server raised, caught before its outer handler.
  class HttpFailure {
    constructor(error, original) {
      this.error = error;
      this.original = original;
    }
  }

  // Calls a request function of a web server, which gives `Err` with the text of its own failure.
  // That failure, or another one, gives a 500 answer and the server goes on; a panic goes on as
  // every panic does. While it runs, the task knows its request (PRG-19), and gives `None` when
  // the function answered in parts.
  function* httpCallHandler(asked, handler, handlers) {
    const request = asked.request;
    const running = { asked, answered: false };
    const task = currentTask;
    const waitingAsked = openAsked.get(asked.number);
    const entry = waitingAsked?.entry.request === request ? waitingAsked.entry : null;
    if (task !== null) runningRequests.set(task, running);
    if (entry !== null) entry.task = task;
    try {
      const response = yield* callRequestFunction(request, handler, handlers);
      return running.answered ? NONE : { tag: "Some", _0: response };
    } finally {
      if (entry !== null) entry.task = null;
      if (task !== null) runningRequests.delete(task);
      endBody(asked.number);
    }
  }
  const httpAsked = () => {
    const running = requestOfTask();
    return running === null ? NONE : { tag: "Some", _0: running.asked };
  };
  const httpAnswering = () => {
    const running = requestOfTask();
    if (running === null || running.answered) return NONE;
    running.answered = true;
    return { tag: "Some", _0: running.asked };
  };
  function* callRequestFunction(request, handler, handlers) {
    const wrapped = { ...handlers };
    for (const key of Object.keys(handlers)) {
      if (key === "Fail" || key.startsWith("Fail[")) {
        const original = handlers[key];
        wrapped[key] = {
          raise: (error) => {
            throw new HttpFailure(error, original);
          },
        };
      }
    }
    const failed = (text) => {
      if (!isTesting) console.error(`error: ${text}`);
      return { status: 500, headers: [], body: [] };
    };
    try {
      const result = yield* call(handler, request, wrapped);
      return result.tag === "Ok" ? result._0 : failed(result._0);
    } catch (error) {
      if (error instanceof HttpFailure) {
        const original = error.original;
        return failed(
          typeof original?.format === "function"
            ? original.format(error.error)
            : `a request failed: ${request.url}`,
        );
      }
      throw error;
    }
  }
  Object.assign(system, {
    HttpServer: systemHttpServer,
    HttpsServer: systemHttpsServer,
    HttpSetup: systemHttpSetup,
  });
  closers.push(closeOpenHttp);
  Object.assign(exported, {
    http_call_handler: httpCallHandler,
    http_asked: httpAsked,
    http_answering: httpAnswering,
  });

  // part: parts needs: core, http, server
  // Bodies in parts (PRG-19). The body of a request of a server in parts is a stream with the
  // number of the request, which `Http.read` reads one chunk of Node at a time, so a program that
  // reads slowly makes the client wait. A writer sends a body: for a server, `res.write` takes the
  // bytes and says when its buffer is full, and `write` then waits for `drain`; for the client,
  // `fetch` pulls from a `ReadableStream` that holds at most one part, and `write` waits until it
  // was pulled.
  const openWriters = new Map();
  let lastWriter = 0;
  const closedProblem = (message) => ({ tag: "Closed", _0: message });
  const clientGone = (writer) => httpError(writer.url, closedProblem("the client went away"));
  const isNode = () => typeof globalThis.process?.versions?.node === "string";
  const listenParts = waiting(function* (address) {
    return yield* listenServer(address, serverSettings(true, NONE));
  });
  const answerParts = (askedArg, status, headers) => {
    const state = openAsked.get(askedArg.number);
    if (state === undefined) panic("the request was already answered");
    openAsked.delete(askedArg.number);
    const entry = state.entry;
    entry.answered = true;
    lastWriter = newNumber(lastWriter, openWriters);
    const res = entry.res;
    const writer = { number: lastWriter, isServer: true, res, entry, url: askedArg.from };
    writer.ended = false;
    writer.gone = entry.dropped || entry.skipped || state.server.closed;
    writer.gone ||= res.writableEnded || res.destroyed;
    openWriters.set(writer.number, writer);
    if (writer.gone) return ok({ number: writer.number });
    try {
      for (const header of headers) {
        const name = String(header.name);
        const previous = res.getHeader(name);
        if (previous === undefined) res.setHeader(name, header.value);
        else if (Array.isArray(previous)) res.setHeader(name, [...previous, header.value]);
        else res.setHeader(name, [previous, header.value]);
      }
      res.statusCode = status;
      if (bodyIsLeft(entry)) res.setHeader("connection", "close");
      res.flushHeaders();
    } catch {
      return httpError(askedArg.from, { tag: "NoAnswer", _0: "the answer could not be sent" });
    }
    return ok({ number: writer.number });
  };
  // Waits until `res` can take more, or is closed.
  const drained = (res) => {
    let stop = () => {};
    const promise = new Promise((resolve) => {
      const done = (value) => {
        res.off("drain", onDrain);
        res.off("close", onClose);
        resolve(value);
      };
      const onDrain = () => done(true);
      const onClose = () => done(false);
      stop = () => done(false);
      res.on("drain", onDrain);
      res.on("close", onClose);
    });
    return new PromiseWait(promise, () => stop());
  };
  function* writeServer(writer, bytes) {
    const res = writer.res;
    if (writer.gone || res.destroyed) return clientGone(writer);
    if (bytes.length === 0) return ok(undefined);
    let more;
    try {
      more = res.write(Uint8Array.from(bytes));
    } catch (error) {
      return httpError(writer.url, httpProblem(error));
    }
    if (more) return ok(undefined);
    const went = !(yield drained(res));
    return went ? clientGone(writer) : ok(undefined);
  }
  // Waits until `fetch` pulled the parts that wait, or the request failed.
  const pulled = (writer) => {
    const promise = new Promise((resolve) => {
      writer.pulled = resolve;
    });
    return new PromiseWait(promise, () => {
      writer.pulled = null;
    });
  };
  const wakeWriter = (writer) => {
    const waiter = writer.pulled;
    writer.pulled = null;
    if (waiter !== null) waiter();
  };
  function* writeClient(writer, bytes) {
    if (writer.failure !== null) return httpError(writer.url, writer.failure);
    if (writer.answered || bytes.length === 0) return ok(undefined);
    writer.body.enqueue(Uint8Array.from(bytes));
    while (writer.body.desiredSize <= 0 && writer.failure === null && !writer.answered) {
      yield pulled(writer);
    }
    return writer.failure === null ? ok(undefined) : httpError(writer.url, writer.failure);
  }
  const openWriter = (number) => {
    const writer = openWriters.get(number);
    if (writer === undefined) panic("the writer was stopped");
    return writer;
  };
  const writeParts = waiting(function* (writerArg, bytes) {
    const writer = openWriter(writerArg.number);
    if (writer.ended) panic("the body was ended already");
    if (writer.isServer) return yield* writeServer(writer, bytes);
    return yield* writeClient(writer, bytes);
  });
  const endParts = waiting(function* (writerArg) {
    const writer = openWriter(writerArg.number);
    if (writer.ended) return ok(undefined);
    writer.ended = true;
    if (!writer.isServer) {
      if (writer.failure === null) writer.body.close();
      return ok(undefined);
    }
    const res = writer.res;
    if (writer.gone || res.destroyed) return clientGone(writer);
    let finish = () => {};
    const promise = new Promise((resolve) => {
      finish = (value) => {
        res.off("close", onClose);
        resolve(value);
      };
      const onClose = () => finish(res.writableFinished);
      res.on("close", onClose);
      res.end(() => finish(true));
    });
    const whole = yield new PromiseWait(promise, () => finish(false));
    return whole ? ok(undefined) : clientGone(writer);
  });
  const breakWriter = (writer) => {
    if (writer.isServer) {
      if (!writer.ended && !writer.res.writableEnded && !writer.res.destroyed) writer.res.destroy();
      return;
    }
    if (writer.replied) return;
    if (writer.failure === null) writer.failure = closedProblem("the request was stopped");
    try {
      writer.body.error(new Error("the request was stopped"));
    } catch {
      // The body has ended already.
    }
    writer.controller.abort();
    wakeWriter(writer);
  };
  const stopParts = (writerArg) => {
    const writer = openWriter(writerArg.number);
    openWriters.delete(writerArg.number);
    breakWriter(writer);
  };
  const sendParts = (request) => {
    const url = request.url;
    const target = httpUrl(url);
    if (target === null) return httpError(url, { tag: "BadUrl" });
    if (!isNode() || typeof globalThis.fetch !== "function") {
      return httpError(url, { tag: "NotAllowed" });
    }
    const method = request.method.tag.toUpperCase();
    if (method === "GET" || method === "HEAD") {
      return httpError(url, {
        tag: "NoAnswer",
        _0: `no answer came, because a ${method} request has no body`,
      });
    }
    lastWriter = newNumber(lastWriter, openWriters);
    const writer = { number: lastWriter, isServer: false, url, ended: false, replied: false };
    writer.failure = null;
    writer.answered = false;
    writer.pulled = null;
    writer.controller = new globalThis.AbortController();
    const body = new globalThis.ReadableStream(
      {
        start: (controller) => {
          writer.body = controller;
        },
        pull: () => wakeWriter(writer),
        cancel: () => {
          writer.answered = true;
          wakeWriter(writer);
        },
      },
      { highWaterMark: 1 },
    );
    const options = {
      method,
      headers: request.headers.map((header) => [header.name, header.value]),
      body,
      duplex: "half",
      redirect: request.follows_redirects ? "follow" : "manual",
      signal: writer.controller.signal,
    };
    writer.response = globalThis.fetch(target, options).then(
      (response) => {
        writer.answered = true;
        wakeWriter(writer);
        return { response };
      },
      (error) => {
        if (writer.failure === null) writer.failure = httpProblem(error);
        wakeWriter(writer);
        return { error };
      },
    );
    openWriters.set(writer.number, writer);
    return ok({ number: writer.number });
  };
  const replyParts = waiting(function* (writerArg) {
    const writer = openWriter(writerArg.number);
    if (writer.isServer) panic("an answer of a server has no reply");
    if (writer.replied) panic("the reply was taken already");
    if (!writer.ended) {
      writer.ended = true;
      if (writer.failure === null) writer.body.close();
    }
    const outcome = yield new PromiseWait(writer.response, () => writer.controller.abort());
    if (outcome.error !== undefined) return httpError(writer.url, httpProblem(outcome.error));
    writer.replied = true;
    return answerStream(outcome.response, writer.controller, writer.url);
  });
  const systemHttpParts = {
    listen: listenParts,
    answer: answerParts,
    send: sendParts,
    write: writeParts,
    end: endParts,
    reply: replyParts,
    stop: stopParts,
  };

  const closeOpenWriters = () => {
    for (const writer of [...openWriters.values()]) breakWriter(writer);
    openWriters.clear();
  };
  Object.assign(system, {
    HttpParts: systemHttpParts,
  });
  closers.push(closeOpenWriters);

  // part: net needs: addresses, core
  // The network, which only Node has. A listener keeps connections that arrive while nobody waits
  // for them, in order. A connection keeps bytes that arrived in parts until they are read. Both
  // have numbers, like files.
  const openListeners = new Map();
  const openConnections = new Map();
  let lastListener = 0;
  let lastConnection = 0;
  const netError = (address, problem) => ({ tag: "Err", _0: { address, problem } });
  const netClosed = (address) => netError(address, { tag: "Closed" });
  const netModule = () => globalThis.process?.getBuiltinModule?.("node:net");
  const netProblemOf = (error) => {
    const code = error?.code;
    if (code === "EADDRINUSE") return { tag: "InUse" };
    if (code === "ECONNREFUSED") return { tag: "Refused" };
    if (code === "EACCES" || code === "EPERM") return { tag: "NotAllowed" };
    if (
      code === "ENOTFOUND" ||
      code === "EAI_AGAIN" ||
      code === "EAI_NONAME" ||
      code === "EINVAL" ||
      code === "EADDRNOTAVAIL"
    ) {
      return { tag: "BadAddress" };
    }
    return { tag: "Other", _0: netMessage(error) };
  };
  const wakeReaders = (state) => {
    const readers = state.readers;
    state.readers = [];
    for (const waiter of readers) {
      if (!waiter.done) {
        waiter.done = true;
        waiter.resolve();
      }
    }
  };
  const failWriters = (state) => {
    for (const writer of [...state.writers]) writer.fail();
  };
  const closeConnectionState = (state) => {
    if (state.closed) return;
    state.closed = true;
    openConnections.delete(state.number);
    state.buffered = new Uint8Array(0);
    wakeReaders(state);
    failWriters(state);
    state.socket.destroy();
  };
  const peerOf = (socket) => {
    const host = socket.remoteAddress ?? "unknown";
    return socket.remotePort === undefined ? host : netAddressText(host, socket.remotePort);
  };
  const makeConnection = (socket, peer) => {
    lastConnection = newNumber(lastConnection, openConnections);
    const number = lastConnection;
    const state = {
      number,
      peer,
      socket,
      buffered: new Uint8Array(0),
      ended: false,
      lost: false,
      closed: false,
      readers: [],
      writers: new Set(),
    };
    socket.on("data", (chunk) => {
      if (state.closed) return;
      const part = chunk instanceof Uint8Array ? chunk : Uint8Array.from(chunk);
      if (part.length === 0) return;
      const all = new Uint8Array(state.buffered.length + part.length);
      all.set(state.buffered);
      all.set(part, state.buffered.length);
      state.buffered = all;
      wakeReaders(state);
    });
    socket.on("end", () => {
      state.ended = true;
      wakeReaders(state);
      failWriters(state);
    });
    socket.on("error", () => {
      state.lost = true;
      wakeReaders(state);
      failWriters(state);
    });
    socket.on("close", () => {
      if (!state.closed && !state.ended) state.lost = true;
      state.ended = true;
      wakeReaders(state);
      failWriters(state);
    });
    openConnections.set(number, state);
    return state;
  };
  const acceptSocket = (socket) => {
    const connection = makeConnection(socket, peerOf(socket));
    return ok({ number: connection.number, peer: connection.peer });
  };
  const acceptArrived = (listener, socket) => {
    while (listener.waiters.length > 0) {
      const waiter = listener.waiters.shift();
      if (waiter.done) continue;
      const connection = makeConnection(socket, peerOf(socket));
      const answer = ok({ number: connection.number, peer: connection.peer });
      waiter.done = true;
      waiter.handed = connection;
      waiter.resolve(answer);
      return;
    }
    listener.queue.push(socket);
  };
  const stopListenerState = (listener) => {
    if (listener.closed) return;
    listener.closed = true;
    openListeners.delete(listener.number);
    for (const socket of listener.queue) socket.destroy();
    listener.queue = [];
    const waiters = listener.waiters;
    listener.waiters = [];
    for (const waiter of waiters) {
      if (!waiter.done) {
        waiter.done = true;
        waiter.resolve(netClosed(listener.address));
      } else if (waiter.handed !== null) {
        const handed = waiter.handed;
        waiter.handed = null;
        closeConnectionState(handed);
      }
    }
    if (listener.server.listening) listener.server.close();
  };
  const closeOpenNet = () => {
    for (const listener of [...openListeners.values()]) stopListenerState(listener);
    openListeners.clear();
    for (const state of [...openConnections.values()]) closeConnectionState(state);
    openConnections.clear();
  };
  const listenNet = waiting(function* (address) {
    const net = netModule();
    if (net === undefined) return netError(address, { tag: "NotAllowed" });
    const parsed = parseNetAddress(address);
    if (parsed === null) return netError(address, { tag: "BadAddress" });
    let server = null;
    let listener = null;
    let canceled = false;
    let settled = false;
    const promise = new Promise((resolve) => {
      server = net.createServer();
      listener = {
        number: 0,
        address,
        server,
        queue: [],
        waiters: [],
        closed: false,
      };
      const onError = (error) => {
        if (settled) return;
        settled = true;
        if (canceled) resolve(undefined);
        else resolve(netError(address, netProblemOf(error)));
      };
      server.once("error", onError);
      server.on("connection", (socket) => {
        if (listener.closed) {
          socket.destroy();
          return;
        }
        acceptArrived(listener, socket);
      });
      server.listen({ host: parsed.host, port: parsed.port }, () => {
        if (settled) return;
        settled = true;
        server.off("error", onError);
        server.on("error", () => {});
        if (canceled) {
          if (server.listening) server.close();
          resolve(undefined);
          return;
        }
        const bound = server.address();
        const host = typeof bound === "object" && bound !== null ? bound.address : parsed.host;
        const port = typeof bound === "object" && bound !== null ? bound.port : parsed.port;
        listener.address = netAddressText(host, port);
        lastListener = newNumber(lastListener, openListeners);
        listener.number = lastListener;
        openListeners.set(listener.number, listener);
        resolve(ok({ number: listener.number, address: listener.address }));
      });
    });
    return yield new PromiseWait(promise, () => {
      canceled = true;
      if (listener !== null) stopListenerState(listener);
    });
  });
  const acceptNet = waiting(function* (listenerArg) {
    const listener = openListeners.get(listenerArg.number);
    if (listener === undefined || listener.closed) panic("the listener was stopped");
    if (listener.queue.length > 0) return acceptSocket(listener.queue.shift());
    const waiter = { done: false, handed: null, resolve: undefined };
    const promise = new Promise((resolve) => {
      waiter.resolve = resolve;
      listener.waiters.push(waiter);
    });
    return yield new PromiseWait(promise, () => {
      if (!waiter.done) {
        waiter.done = true;
        const index = listener.waiters.indexOf(waiter);
        if (index >= 0) listener.waiters.splice(index, 1);
      } else if (waiter.handed !== null) {
        const handed = waiter.handed;
        waiter.handed = null;
        closeConnectionState(handed);
      }
    });
  });
  const connectNet = waiting(function* (address) {
    const net = netModule();
    if (net === undefined) return netError(address, { tag: "NotAllowed" });
    const parsed = parseNetAddress(address);
    if (parsed === null) return netError(address, { tag: "BadAddress" });
    let socket = null;
    let connection = null;
    let canceled = false;
    let settled = false;
    const promise = new Promise((resolve) => {
      try {
        socket = net.connect({ host: parsed.host, port: parsed.port });
      } catch (error) {
        settled = true;
        resolve(netError(address, netProblemOf(error)));
        return;
      }
      socket.on("error", () => {});
      const onError = (error) => {
        if (settled) return;
        settled = true;
        socket.destroy();
        if (canceled) resolve(undefined);
        else resolve(netError(address, netProblemOf(error)));
      };
      socket.once("error", onError);
      socket.once("connect", () => {
        if (settled) return;
        settled = true;
        socket.off("error", onError);
        if (canceled) {
          socket.destroy();
          resolve(undefined);
          return;
        }
        connection = makeConnection(socket, peerOf(socket));
        resolve(ok({ number: connection.number, peer: connection.peer }));
      });
    });
    return yield new PromiseWait(promise, () => {
      canceled = true;
      if (connection !== null) {
        const connected = connection;
        connection = null;
        closeConnectionState(connected);
      } else if (socket !== null) {
        socket.destroy();
      }
    });
  });
  const readNet = waiting(function* (connectionArg, count) {
    const state = openConnections.get(connectionArg.number);
    if (state === undefined || state.closed) panic("the connection was closed");
    if (count === 0) return ok([]);
    while (true) {
      if (state.closed) return netClosed(state.peer);
      if (state.buffered.length > 0) {
        const take = Math.min(count, state.buffered.length);
        const part = state.buffered.subarray(0, take);
        state.buffered = state.buffered.subarray(take);
        return ok(Array.from(part));
      }
      if (state.lost) return netClosed(state.peer);
      if (state.ended) return ok([]);
      const waiter = { done: false, resolve: undefined };
      const promise = new Promise((resolve) => {
        waiter.resolve = resolve;
        state.readers.push(waiter);
      });
      yield new PromiseWait(promise, () => {
        if (!waiter.done) {
          waiter.done = true;
          const index = state.readers.indexOf(waiter);
          if (index >= 0) state.readers.splice(index, 1);
        }
      });
    }
  });
  const writeNet = waiting(function* (connectionArg, bytes) {
    const state = openConnections.get(connectionArg.number);
    if (state === undefined || state.closed) panic("the connection was closed");
    if (state.lost || state.ended) return netClosed(state.peer);
    if (bytes.length === 0) return ok(undefined);
    const data = Uint8Array.from(bytes);
    const entry = { done: false, resolve: undefined, fail: null };
    entry.fail = () => {
      if (entry.done) return;
      entry.done = true;
      state.writers.delete(entry);
      entry.resolve(netClosed(state.peer));
    };
    const promise = new Promise((resolve) => {
      entry.resolve = resolve;
      state.writers.add(entry);
      const finish = (error) => {
        if (entry.done) return;
        entry.done = true;
        state.writers.delete(entry);
        const answer =
          (error === undefined || error === null) &&
          !state.lost &&
          !state.closed &&
          !state.ended
            ? ok(undefined)
            : netClosed(state.peer);
        resolve(answer);
      };
      try {
        state.socket.write(data, finish);
      } catch {
        finish(new Error("the write failed"));
      }
    });
    return yield new PromiseWait(promise, () => {
      entry.done = true;
      state.writers.delete(entry);
    });
  });
  const closeNet = (connection) => {
    const state = openConnections.get(connection.number);
    if (state === undefined || state.closed) panic("the connection was closed");
    closeConnectionState(state);
  };
  const stopNet = (listenerArg) => {
    const listener = openListeners.get(listenerArg.number);
    if (listener === undefined || listener.closed) panic("the listener was stopped");
    stopListenerState(listener);
  };
  const systemNet = {
    listen: listenNet,
    accept: acceptNet,
    connect: connectNet,
    read: readNet,
    write: writeNet,
    close: closeNet,
    stop: stopNet,
  };

  Object.assign(system, {
    Net: systemNet,
  });
  closers.push(closeOpenNet);

  // part: tests needs: core
  // Waits until the timers that foreign code has started are done, so that what they call belongs
  // to the test that started them. Only Node says which timers there are. What waits for a promise
  // that is ready, as the code after an `await`, runs before the first look at the timers.
  // A timer that repeats is never done. After `limit` milliseconds, the timers are stopped, and the
  // answer is `false`.
  const { setTimeout: waitTimer, setImmediate: waitShortly = waitTimer } = globalThis;
  const startedTimers = new Set();
  const timersAreDone = async (limit) => {
    const waits = () => {
      const active = globalThis.process?.getActiveResourcesInfo?.() ?? [];
      return active.includes("Timeout") || active.includes("Immediate");
    };
    const end = Date.now() + limit;
    await new Promise((done) => waitShortly(done));
    while (waits()) {
      if (Date.now() > end) {
        for (const stop of startedTimers) stop();
        startedTimers.clear();
        return false;
      }
      await new Promise((done) => waitTimer(done, 1));
    }
    startedTimers.clear();
    return true;
  };

  // Remembers the timers that foreign code starts from now on, and how to stop each.
  const watchTimers = () => {
    const kinds = { setTimeout: "clearTimeout", setInterval: "clearInterval" };
    for (const [start, stop] of Object.entries(kinds)) {
      const original = globalThis[start];
      globalThis[start] = (...values) => {
        const timer = original(...values);
        startedTimers.add(() => globalThis[stop](timer));
        return timer;
      };
    }
  };

  // Colors for the result of a test, if `asterion` asks for them: blue for what only the left value
  // has and orange for the right one, as in the messages of the compiler.
  const hasColors = globalThis.process?.env?.ASTERION_COLORS !== undefined;
  const painted = (code, text) => (hasColors ? `\u001b[${code}m${text}\u001b[0m` : text);
  const paintedMessage = (message) =>
    message
      .split("\n")
      .map((line) => {
        if (/^    (- |left: )/.test(line)) return painted("38;5;33", line);
        return /^    (\+ |right: )/.test(line) ? painted("38;5;166", line) : line;
      })
      .join("\n");

  Object.assign(exported, {
    // Runs all tests, also after one fails. `effects` are the ways in which a test can fail.
    // A panic in a value outside of functions ends the run, as it ends a program (PRG-05).
    // A test is done when the timers that it started are done, and a panic in what they call
    // is a panic of the test.
    test: async (tests, values) => {
      isTesting = true;
      const broken = problem(() => values());
      if (broken !== undefined) {
        console.error(`panic: ${broken.panic}`);
        setExitCode(101);
        return;
      }
      watchTimers();
      let passed = 0;
      for (const { name, effects = [], run } of tests) {
        let found = problem((fail) => run(Object.fromEntries(effects.map((key) => [key, fail]))));
        reportLate = (late) => {
          found ??= late;
        };
        const seconds = 5;
        if (!(await timersAreDone(seconds * 1000))) {
          found ??= { panic: `its timers did not end after ${seconds} seconds` };
        }
        if (found === undefined) {
          passed += 1;
          console.log(`${painted("38;5;33", "ok")} ${name}`);
        } else {
          const message = found.panic ?? `it failed with ${show(found.error)}`;
          console.log(`${painted("1;31", "failed")} ${name}: ${paintedMessage(message)}`);
        }
      }
      console.log(`${passed} of ${tests.length} tests passed`);
      isTesting = false;
      if (passed < tests.length) setExitCode(1);
    },
  });

  // part: end needs: core
  for (const handler of Object.values(system)) handler[lasting] = true;
  for (const handler of Object.values(systemWaiting)) handler[lasting] = true;
  return exported;
})();
