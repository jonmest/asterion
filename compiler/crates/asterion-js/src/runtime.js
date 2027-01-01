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
  // connection closes, the parent is gone and Node ends with it (PRG-05). A thread of its own looks
  // at the connection, because a test that never ends keeps this one busy.
  const runParent = globalThis.process?.env?.ASTERION_RUN_PARENT;
  if (runParent !== undefined) {
    delete globalThis.process.env.ASTERION_RUN_PARENT;
    const threads = globalThis.process.getBuiltinModule?.("node:worker_threads");
    if (threads !== undefined) {
      const watch = `
        const socket = require("node:net").connect({ host: "127.0.0.1", port: ${Number(runParent)} });
        const end = () => process.kill(process.pid, "SIGKILL");
        socket.on("error", end);
        socket.on("close", end);`;
      new threads.Worker(watch, { eval: true, execArgv: [] }).unref();
    }
  }

  class Panic extends Error {}

  // Whether the program has a bug, so that nothing else should run.
  let hasPanicked = false;
  // Whether code of the program runs now, and not only foreign code that it has passed functions to.
  let isRunning = false;
  // The task currently being stepped by a scheduler, or `null` outside of a scheduler.
  let currentTask = null;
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

  const panic = (message) => {
    hasPanicked = true;
    throw new Panic(message);
  };

  // A panic in the code of the program also says where, with the path of the file and the line
  // that the compiler gives (MODE-26). Only the failing path gets here, so the places that the
  // checks below are called with cost nothing otherwise.
  const panicAt = (message, place) => panic(place === undefined ? message : `${message}\n  ${place}`);

  // Checks the result of a calculation. JavaScript has a second zero, `-0`, which becomes `0`.
  const integer = (type, smallest, largest) => {
    const tooLarge = `the result is too large or too small for \`${type}\`, which goes from ${smallest} to ${largest}`;
    if (typeof smallest === "bigint") {
      return (value, place) => {
        if (value < smallest || value > largest) panicAt(tooLarge, place);
        return value;
      };
    }
    return (value, place) => {
      if (value < smallest || value > largest) panicAt(tooLarge, place);
      return value === 0 ? 0 : value;
    };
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

  // How many clauses of one `handle` can wait after `resume`: as many as natively (`rests.rs`).
  const MOST_WAITING = 5_000_000;
  const wait = (waiting, clause, operation) => {
    if (waiting.length >= MOST_WAITING) {
      panic(
        `\`${operation}\` was called too often: its clause has code after \`resume\`, which only runs when the code in the ` +
          `\`handle\` has ended, and a \`handle\` allows ${MOST_WAITING} such calls. End the clause with its answer in ` +
          "place of `resume`, and collect the result in a `mut` variable before it: `total += x; x`",
      );
    }
    waiting.push(clause);
  };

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
      (clause, operation) =>
      (...values) => {
        const running = clause(...values);
        const { value, done } = running.next();
        if (done) stop(value);
        wait(waiting, running, operation);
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

  // Marks deferred code that a handler further out can stop, and with it the block (EXP-61).
  const leaves = Symbol("leaves");
  const goingOn = (run) => {
    run[leaves] = true;
    return run;
  };
  const checkStop = (error, run) => {
    if (!(error instanceof Stop)) throw error;
    if (!run[leaves]) panic("`stop` in a clause ended the code of a `defer`, which always has to run to its end");
    return error;
  };

  // Runs the deferred code of a block, the last one first. A handler further out cannot stop it.
  const cleanUp = (deferred) => {
    let stop;
    while (deferred.length > 0 && !hasPanicked) {
      const run = deferred.pop();
      try {
        run();
      } catch (error) {
        stop = checkStop(error, run);
      }
    }
    if (stop !== undefined) throw stop;
  };

  // A request from a generator to wait for `micros` microseconds.
  class Wait {
    constructor(micros, scheduler = undefined) {
      this.micros = micros;
      this.scheduler = scheduler;
    }
  }

  // Identifies which scheduler owns an `Async` handler object.
  const schedulerOf = Symbol("scheduler");
  const REAL = {};

  // A request from a generator to wait until `promise` is settled.
  class PromiseWait {
    constructor(promise, cancel = undefined, foreignName = undefined) {
      this.promise = promise;
      this.cancel = cancel;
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

  // Deferred code that a handler further out can stop. What ended the block then goes on.
  const ending = (run) => {
    const end = (error) => {
      if (!(error instanceof Stop)) throw error;
    };
    if (run[waits] !== undefined) {
      return waiting(function* () {
        try {
          yield* call(run);
        } catch (error) {
          end(error);
        }
      });
    }
    return () => {
      try {
        run();
      } catch (error) {
        end(error);
      }
    };
  };

  const escapes = { "\n": "\\n", "\r": "\\r", "\t": "\\t", '"': '\\"', "\\": "\\\\", "${": "\\${" };

  // Text as it is written in Asterion.
  const quote = (text) => {
    const escape = (found) => escapes[found] ?? `\\u{${found.codePointAt(0).toString(16)}}`;
    return `"${text.replace(/["\\]|\$\{|[\p{Cc}\u202a-\u202e\u2066-\u2069]/gu, escape)}"`;
  };

  const FULL_STACK = "the program ran out of stack: too many calls are inside each other, as when a function calls itself without end";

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
    let own;
    while (at < calls.marks.length) {
      const lines = next();
      line += lines;
      const columns = next();
      column = (lines === 0 ? column : 0) + columns;
      const name = 2 * next();
      place += next();
      const file = calls.files[calls.functions[name + 1]];
      // One in the same place as the one before it is the call that the code of that one is in.
      if (lines !== 0 || columns !== 0) places.set(`${line}:${column}`, (own = []));
      own.push({ at: `  ${file}:${place}`, name: calls.functions[name] });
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
    const found = placesOf(error);
    const lines = message.split("\n").filter((line) => line !== found[0]?.at);
    return lines.join("\n") + listing(found.map(callLine), message === FULL_STACK);
  };

  // The places in the code of the program of the calls that had not ended when an error was made.
  const placesOf = (error) => {
    const places = callPlaces();
    return (error.calls ?? callsOf(error)).flatMap((call) => places.get(call) ?? []);
  };
  const callLine = ({ at, name }) => `${at} in ${name}`;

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
    closeAll();
    printRest();
    if (found === undefined) {
      setExitCode(code);
      return;
    }
    const isPanic = "panic" in found;
    const text = isPanic ? `panic: ${found.panic}` : `error: ${found.error}`;
    console.error(text);
    setExitCode(isPanic ? 101 : 1);
    if (globalThis.document === undefined) return;
    // The page can show this itself, or tell its service, and `asterion dev` shows the whole text.
    const ended = new CustomEvent("asterion-ended", { detail: text, cancelable: true });
    if (globalThis.dispatchEvent(ended)) showEnd();
  };

  // Shows people that the program of the page has ended. The part `page` replaces it.
  let showEnd = () => {};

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

  // Bytes from the secure source of the system, which gives at most 65536 at once. For a few, it is
  // asked for many at once.
  const ahead = [];
  const randomBytes = (count) => {
    const bytes = [];
    while (bytes.length < count) {
      if (ahead.length === 0) {
        const size = Math.min(Math.max(count - bytes.length, 1024), 65536);
        ahead.push(...crypto.getRandomValues(new Uint8Array(size)));
      }
      bytes.push(...ahead.splice(-(count - bytes.length)));
    }
    return bytes;
  };

  // The standard output and the standard error. The console of a browser has only whole lines, so
  // text without a line end waits there for one, or for the end of the program.
  const output = { waiting: "", stream: "stdout", line: (text) => console.log(text) };
  const errorOutput = { waiting: "", stream: "stderr", line: (text) => console.error("%s", text) };
  const writeTo = (to, text) => {
    const stream = globalThis.process?.[to.stream];
    if (stream !== undefined) {
      stream.write(text);
      return;
    }
    to.waiting += text;
    const end = to.waiting.lastIndexOf("\n");
    if (end < 0) return;
    to.line(to.waiting.slice(0, end));
    to.waiting = to.waiting.slice(end + 1);
  };
  const print = (text) => writeTo(output, text);
  const printRest = () => {
    for (const to of [output, errorOutput]) if (to.waiting !== "") writeTo(to, "\n");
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
  // blocking.
  const system = {};
  const systemWaiting = {};
  // `Date.now` has whole milliseconds, and `performance.now` has parts of them but does not know when
  // somebody sets the clock. So the second one counts on from the first, and what it gives is always in
  // the millisecond that `Date.now` says.
  let clockStart = performance.timeOrigin;
  const clockNow = () => {
    const millis = Date.now();
    const since = performance.now();
    const at = clockStart + since;
    if (at < millis || at >= millis + 1) clockStart = millis + (at < millis ? 0 : 0.999) - since;
    return BigInt(Math.floor((clockStart + since) * 1000));
  };
  Object.assign(system, {
    // A `Time` and a `Duration` are microseconds, and an `i64` is a BigInt.
    Clock: {
      now: clockNow,
      elapsed: () => BigInt(Math.floor(performance.now() * 1000)),
      zone: () => {
        const name = Intl.DateTimeFormat().resolvedOptions().timeZone ?? "UTC";
        try {
          // A browser that does not know its zone calls it `Etc/Unknown`, which it does not take.
          new Intl.DateTimeFormat("en", { timeZone: name });
          return ok(name);
        } catch {
          // What `Zone.parse` says about it.
          const form = "a time zone such as `Europe/Stockholm`";
          return { tag: "Err", _0: { text: name, form, problem: { tag: "NotRead" } } };
        }
      },
    },
    Random: { bytes: randomBytes },
    IO: {},
  });

  // The names of `$`.
  const exported = {};
  // A list with no elements never changes, so all of them are the same value.
  const emptyList = { tag: "Empty" };
  const list = (elements, rest = emptyList) => {
    for (let at = elements.length - 1; at >= 0; at -= 1) {
      rest = { tag: "Link", _0: elements[at], _1: rest };
    }
    return rest;
  };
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
    list,
    quote,
    write_note: (text) => console.error("%s", text),
    handle,
    cleanUp,
    ending,
    goingOn,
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
    attempt: (run) => {
      const owner = {};
      try {
        const value = run({
          raise: (error) => {
            throw new Stop(owner, { tag: "Err", _0: error });
          },
        });
        return { tag: "Ok", _0: value };
      } catch (error) {
        if (error instanceof Stop && error.owner === owner) return error.value;
        throw error;
      }
    },

    // The mark of a type parameter for effects that stands for none.
    none: Symbol("no effects"),

    // Makes the handlers of a caller findable under `mark`, also after code inside has added its own.
    mark: (handlers = {}, mark) => {
      if (mark in handlers) return handlers;
      const marked = { ...handlers };
      marked[mark] = marked;
      return marked;
    },

    // Puts a value into a cell of `std/core/cell` and gives the one that was there.
    cell_swap: (cell, value) => {
      const before = cell.value;
      cell.value = value;
      return before;
    },
    cell_read: (cell) => cell.value,
    // Nothing else runs between reading a cell and this, but the function for the new value can have
    // changed the same cell.
    cell_replace: (cell, before, after) => {
      if (cell.value !== before) return false;
      cell.value = after;
      return true;
    },

    // The text of several effects, in which their order does not matter.
    row: (effects) => `{${[...new Set(effects)].sort().join(", ")}}`,

    // Taking the remainder away first makes the division exact. BigInt divides as integers do.
    divide: (left, right, place) => {
      checkDivisor(right, place);
      return typeof left === "bigint" ? left / right : (left - (left % right)) / right;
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
  // Yielded where deferred code ends. `return()` stops a generator, but what runs in its `finally` may
  // wait, and a generator that is called with `yield*` then goes on as if nothing had stopped it. So
  // whoever stopped it stops it here once more: the scheduler, if the task is cancelled, and
  // `closeRunning`, if a clause is closed. For all others it means nothing.
  const CANCEL_CHECK = new TaskOp(OP_CANCEL, undefined, undefined);
  const CLOSE_CHECK = new TaskOp(OP_CANCEL, undefined, undefined);
  // How many clauses are closed right now, and the depth of the deferred code outside of tasks.
  let closings = 0;
  const outsideOfTasks = { deferDepth: 0, unwinding: false, stopsAfterDefers: false };

  // Wraps the value passed to `resume` inside `handleWaiting`, apart from `Wait` requests.
  class Resume {
    constructor(value) {
      this.value = value;
    }
  }

  // Runs a generator that handles `Async` inside code without `Async`.
  const drain = (generator) => {
    let step = generator.next();
    while (step.value === CLOSE_CHECK) step = generator.next();
    if (!step.done) {
      if (step.value instanceof TaskOp) {
        panic("a task cannot start here, because a `handle` around it answers the operations of `Async` itself");
      }
      panic("code waited without a handler for `Async`");
    }
    return step.value;
  };

  // Stops a generator, also when its `finally` blocks wait.
  function* closeRunning(running) {
    const depth = (currentTask ?? outsideOfTasks).deferDepth;
    closings += 1;
    try {
      let step = running.return();
      while (!step.done) {
        if (step.value === CLOSE_CHECK) {
          const isIts = (currentTask ?? outsideOfTasks).deferDepth === depth;
          step = isIts ? running.return() : running.next();
          continue;
        }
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
    } finally {
      closings -= 1;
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
      if (!kept && !hasPanicked) yield* closeRunning(running);
    }
  }

  // Like `handle`, when the handled code, a clause, or `finish` can wait.
  function* handleWaiting(handlers, run, finish = (value) => value) {
    const owner = {};
    const waitingClauses = [];
    const stop = (value) => {
      throw new Stop(owner, value);
    };
    const pause = (clause, operation) => {
      if (clause[waits] === undefined) {
        return (...values) => {
          const running = clause(...values);
          const { value, done } = running.next();
          if (done) stop(value);
          wait(waitingClauses, running, operation);
          return value.value;
        };
      }
      return waiting(function* (...values) {
        const running = clause(...values);
        const step = yield* drive(running, undefined, false, true);
        if (step.done) stop(step.value);
        wait(waitingClauses, running, operation);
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
      if (waitingClauses.length > 0 && !hasPanicked) {
        // This counts as deferred code: whoever stops it once more must wait until all are closed.
        const task = currentTask ?? outsideOfTasks;
        task.deferDepth += 1;
        try {
          while (waitingClauses.length > 0 && !hasPanicked) {
            yield* closeRunning(waitingClauses.pop());
          }
        } finally {
          task.deferDepth -= 1;
        }
        yield* stopOnceMore(task);
      }
    }
  }

  // Where deferred code of a task ends: lets whoever stopped it stop it here once more.
  function* stopOnceMore(task) {
    // A panic goes on, whatever else stops the task.
    if (hasPanicked) return;
    if ((task.unwinding || task.stopsAfterDefers) && task.deferDepth === 0) yield CANCEL_CHECK;
    if (closings > 0) yield CLOSE_CHECK;
  }

  // Like `cleanUp`, when any deferred expression can wait. Keeps `deferDepth` on the current task
  // so cancellation waits for pending `defer` expressions to finish (EFF-36, EXP-36).
  function* cleanUpWaiting(deferred) {
    const task = currentTask ?? outsideOfTasks;
    task.deferDepth += 1;
    let stop;
    try {
      while (deferred.length > 0 && !hasPanicked) {
        const run = deferred.pop();
        try {
          yield* call(run);
        } catch (error) {
          stop = checkStop(error, run);
        }
      }
    } finally {
      task.deferDepth -= 1;
    }
    yield* stopOnceMore(task);
    if (stop !== undefined && !hasPanicked) throw stop;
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

  // The number that the last bits of a type are (TYP-43). JavaScript calculates with 32 bits itself.
  const lastBits = {
    i8: (value) => (value << 24) >> 24,
    i16: (value) => (value << 16) >> 16,
    i32: (value) => value | 0,
    u8: (value) => value & 0xff,
    u16: (value) => value & 0xffff,
    u32: (value) => value >>> 0,
  };

  const onesOf = (word) => {
    let ones = 0;
    // Each round takes the last 1 away.
    for (let left = word; left !== 0; left &= left - 1) ones += 1;
    return ones;
  };

  const lastZerosOf = (word) => 31 - Math.clz32(word & -word);

  const checkedShift = (type) => {
    const { bits } = integers[type];
    const article = type.startsWith("i") ? "an" : "a";
    return (count) => {
      if (count >= bits) panic(`cannot shift ${article} \`${type}\` by ${count} bits`);
      return count;
    };
  };

  // Going around at the ends (TYP-43) and the bits (TYP-48) of a type with up to 32 bits, without a
  // BigInt.
  const smallBitsOf = (type) => {
    const { bits } = integers[type];
    const own = lastBits[type];
    const checked = checkedShift(type);
    const word = (value) => (bits < 32 ? value & (2 ** bits - 1) : value >>> 0);
    return {
      [`wrapping_add_${type}`]: (value, other) => own(value + other),
      [`wrapping_sub_${type}`]: (value, other) => own(value - other),
      [`wrapping_mul_${type}`]: (value, other) => own(Math.imul(value, other)),
      [`bit_and_${type}`]: (value, other) => own(value & other),
      [`bit_or_${type}`]: (value, other) => own(value | other),
      [`bit_xor_${type}`]: (value, other) => own(value ^ other),
      [`shift_left_${type}`]: (value, count) => own(value << checked(count)),
      [`shift_right_${type}`]: (value, count) =>
        type === "u32" ? value >>> checked(count) : value >> checked(count),
      [`count_ones_${type}`]: (value) => onesOf(word(value)),
      [`leading_zeros_${type}`]: (value) => Math.clz32(word(value)) - (32 - bits),
      [`trailing_zeros_${type}`]: (value) =>
        value === 0 ? bits : lastZerosOf(word(value)),
    };
  };

  // The same for `i64`, `u64`, and `usize`.
  const largeBitsOf = (type) => {
    const { bits } = integers[type];
    const big = Boolean(integers[type].big);
    const checked = checkedShift(type);
    const last = type.startsWith("i") ? BigInt.asIntN : BigInt.asUintN;
    const both = (calculate) =>
      big
        ? (value, other) => last(bits, calculate(value, other))
        : (value, other) => Number(last(bits, calculate(BigInt(value), BigInt(other))));
    const shiftLeft = big
      ? (value, count) => last(bits, value << BigInt(checked(count)))
      : (value, count) => Number(last(bits, BigInt(value) << BigInt(checked(count))));
    const shiftRight = big
      ? (value, count) => last(bits, value >> BigInt(checked(count)))
      : (value, count) => Number(last(bits, BigInt(value) >> BigInt(checked(count))));
    const countOnes = big
      ? (value) => {
          const high = Number(BigInt.asUintN(64, value) >> 32n);
          const low = Number(BigInt.asUintN(32, value));
          return onesOf(high) + onesOf(low);
        }
      : (value) => onesOf(Math.floor(value / 2 ** 32)) + onesOf(value >>> 0);
    const leadingZeros = big
      ? (value) => {
          const high = Number(BigInt.asUintN(64, value) >> 32n);
          const low = Number(BigInt.asUintN(32, value));
          return (high === 0 ? 32 + Math.clz32(low) : Math.clz32(high)) - (64 - bits);
        }
      : (value) => {
          const high = Math.floor(value / 2 ** 32);
          return (high === 0 ? 32 + Math.clz32(value >>> 0) : Math.clz32(high)) - (64 - bits);
        };
    const trailingZeros = big
      ? (value) => {
          const high = Number(BigInt.asUintN(64, value) >> 32n);
          const low = Number(BigInt.asUintN(32, value));
          if (low !== 0) return lastZerosOf(low);
          return high === 0 ? bits : 32 + lastZerosOf(high);
        }
      : (value) => {
          const low = value >>> 0;
          if (low !== 0) return lastZerosOf(low);
          const high = Math.floor(value / 2 ** 32);
          return high === 0 ? bits : 32 + lastZerosOf(high);
        };
    return {
      [`wrapping_add_${type}`]: both((value, other) => value + other),
      [`wrapping_sub_${type}`]: both((value, other) => value - other),
      [`wrapping_mul_${type}`]: both((value, other) => value * other),
      [`bit_and_${type}`]: both((value, other) => value & other),
      [`bit_or_${type}`]: both((value, other) => value | other),
      [`bit_xor_${type}`]: both((value, other) => value ^ other),
      [`shift_left_${type}`]: shiftLeft,
      [`shift_right_${type}`]: shiftRight,
      [`count_ones_${type}`]: countOnes,
      [`leading_zeros_${type}`]: leadingZeros,
      [`trailing_zeros_${type}`]: trailingZeros,
    };
  };

  // Finds out whether the number in a text fits a type, and reads it. What is no number of the type is 0.
  const wholeNumber = /^-?[0-9]+$/;
  const reading = (type) => {
    const { smallest, largest, big } = integers[type];
    return {
      [`fits_${type}`]: (text) => {
        const value = BigInt(text);
        return value >= smallest && value <= largest;
      },
      [`read_${type}`]: (text) => {
        const value = wholeNumber.test(text) ? BigInt(text) : 0n;
        const fitting = value >= smallest && value <= largest ? value : 0n;
        return big ? fitting : Number(fitting);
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

  // The same number in another type, which it fits.
  const wholeToWhole = (from, to) => {
    const kept = Boolean(integers[from].big) === Boolean(integers[to].big);
    const convert = kept ? (value) => value : integers[to].big ? BigInt : Number;
    return { [`convert_${from}_to_${to}`]: convert, [`narrow_${from}_to_${to}`]: convert };
  };

  const wholeToFloat = (from, to) => ({
    [`convert_${from}_to_${to}`]: (value) => {
      if (to === "f64") return Number(value);
      return typeof value === "bigint" ? bigToF32(value) : Math.fround(value);
    },
  });

  // Without its fraction. There is no `-0` among the whole numbers.
  const floatToWhole = (from, to) => ({
    [`narrow_${from}_to_${to}`]: (value) =>
      integers[to].big ? BigInt(Math.trunc(value)) : Math.trunc(value) + 0,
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
    // JavaScript has `NaN` for 1 raised to `NaN` or to an infinite number, and IEEE 754 has 1.
    pow: (value, power) =>
      value === 1 || (value === -1 && Math.abs(power) === Infinity) ? 1 : Math.pow(value, power),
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
    log2: Math.log2,
    log10: Math.log10,
    asin: Math.asin,
    acos: Math.acos,
    atan: Math.atan,
    atan2: Math.atan2,
    hypot: Math.hypot,
  };

  // The bits of a floating-point number (TYP-48). An `f64` has them as a `BigInt`, as `u64` is.
  const bitsView = new DataView(new ArrayBuffer(8));
  const bitsOfFloat = (type, value) => {
    if (type === "f32") {
      bitsView.setFloat32(0, value);
      return bitsView.getUint32(0);
    }
    bitsView.setFloat64(0, value);
    return bitsView.getBigUint64(0);
  };
  const floatOfBits = (type, bits) => {
    if (type === "f32") {
      bitsView.setUint32(0, bits);
      return bitsView.getFloat32(0);
    }
    bitsView.setBigUint64(0, bits);
    return bitsView.getFloat64(0);
  };

  const floatsOf = (type) => {
    const functions = {
      [`is_nan_${type}`]: (value) => Number.isNaN(value),
      [`is_finite_${type}`]: (value) => Number.isFinite(value),
      [`to_bits_${type}`]: (value) => bitsOfFloat(type, value),
      [`from_bits_${type}`]: (bits) => floatOfBits(type, bits),
    };
    const isF32 = type === "f32";
    const binary = new Set(["pow", "hypot", "atan2"]);
    for (const [name, operation] of Object.entries(floatOperations)) {
      if (binary.has(name)) {
        functions[`${name}_${type}`] = isF32
          ? (value, other) => Math.fround(operation(value, other))
          : operation;
      } else {
        functions[`${name}_${type}`] = isF32 ? (value) => Math.fround(operation(value)) : operation;
      }
    }
    return functions;
  };

  const floats = {};
  for (const type of ["f32", "f64"]) {
    Object.assign(floats, floatsOf(type));
  }

  const integerOperations = {};
  for (const type of Object.keys(integers)) {
    const operations = type in lastBits ? smallBitsOf(type) : largeBitsOf(type);
    Object.assign(integerOperations, operations);
  }

  // Checked and saturating arithmetic (TYP-43).
  const boundedOperations = {};
  const zeroSome = { tag: "None" };
  for (const type of Object.keys(integers)) {
    const info = integers[type];
    const big = Boolean(info.big);
    const smallest = big ? info.smallest : Number(info.smallest);
    const largest = big ? info.largest : Number(info.largest);
    const zero = big ? 0n : 0;
    const minusOne = big ? -1n : -1;
    const some = (value) =>
      value < smallest || value > largest ? zeroSome : { tag: "Some", _0: value };
    const clamp = (value) =>
      value < smallest ? smallest : value > largest ? largest : value;
    const quotient = (a, b) => (big ? a / b : (a - (a % b)) / b);
    const power = (a, e) => {
      let result = big ? 1n : 1;
      let base = a;
      let left = e;
      while (left > 0) {
        if ((left & 1) === 1) {
          result = result * base;
          if (result < smallest || result > largest) return null;
        }
        left = left >>> 1;
        if (left > 0) {
          base = base * base;
          if (base < smallest || base > largest) return null;
        }
      }
      return result;
    };
    Object.assign(boundedOperations, {
      [`try_add_${type}`]: (a, b) => some(a + b),
      [`try_sub_${type}`]: (a, b) => some(a - b),
      [`try_mul_${type}`]: (a, b) => some(a * b),
      [`try_div_${type}`]: (a, b) =>
        b === zero || (a === smallest && b === minusOne)
          ? zeroSome
          : { tag: "Some", _0: quotient(a, b) },
      [`try_rem_${type}`]: (a, b) =>
        b === zero ? zeroSome : { tag: "Some", _0: a % b },
      [`saturating_add_${type}`]: (a, b) => clamp(a + b),
      [`saturating_sub_${type}`]: (a, b) => clamp(a - b),
      [`saturating_mul_${type}`]: (a, b) => clamp(a * b),
      [`integer_pow_${type}`]: (a, e) => {
        const result = power(a, e);
        if (result === null) {
          panic(
            `the result is too large or too small for \`${type}\`, which goes from ${smallest} to ${largest}`,
          );
        }
        return result;
      },
      [`try_pow_${type}`]: (a, e) => {
        const result = power(a, e);
        return result === null ? zeroSome : { tag: "Some", _0: result };
      },
    });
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
    ...boundedOperations,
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
    return text.includes(".") || text.includes("e") ? text : `${text}.0`;
  };

  // JavaScript would write all digits of the `f64` with the same value.
  const shortText = (value) => {
    if (!Number.isFinite(value) || value === 0) return floatText(value);
    let digits = 1;
    while (Math.fround(Number(value.toPrecision(digits))) !== value) digits += 1;
    return floatText(Number(value.toPrecision(digits)));
  };

  // One view for the bits of numbers, which only one calculation uses at a time.
  const decimalView = new DataView(new ArrayBuffer(8));

  // The bits of an `f32`, and the `f32` value of bits.
  const f32Bits = (value) => {
    decimalView.setFloat32(0, value, false);
    return decimalView.getUint32(0, false);
  };

  const f32FromBits = (bits) => {
    decimalView.setUint32(0, bits, false);
    return decimalView.getFloat32(0, false);
  };

  // The exact value of an `f64` as a whole number times a power of two.
  const decomposeDouble = (value) => {
    decimalView.setFloat64(0, value, false);
    const high = decimalView.getUint32(0, false);
    const low = decimalView.getUint32(4, false);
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

  const wholeNumberText = /^-?[0-9]+$/;
  const decimalNumberText = /^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/;
  Object.assign(exported, {
    is_whole_number: (text) => wholeNumberText.test(text),
    is_decimal_number: (text) => decimalNumberText.test(text),
    read_f64: (text) => Number(text),
    number_parse_base: (text, base) => {
      let start = text.startsWith("-") ? 1 : 0;
      if (start === text.length) return 0n;
      let value = 0n;
      const radix = BigInt(base);
      for (let at = start; at < text.length; at += 1) {
        const code = text.charCodeAt(at);
        let digit;
        if (code >= 48 && code <= 57) digit = code - 48;
        else if (code >= 97 && code <= 122) digit = code - 87;
        else if (code >= 65 && code <= 90) digit = code - 55;
        else return 0n;
        if (digit >= base) return 0n;
        value = value * radix + BigInt(digit);
        if (value > 0xffffffffffffffffn) return 0n;
      }
      return value;
    },
    read_f32: readF32,
    compareFloats,
    f32_text: shortText,
    f64_text: floatText,
    text_append_i64: (text, number) => text + String(number),
    text_append_u64: (text, number) => text + String(number),
    text_append_f64: (text, value) => text + floatText(value),
  });

  // part: text needs: core
  // Says with a negative number, zero, or a positive number how two texts are ordered. JavaScript
  // has two halves for characters above U+FFFF, which are smaller than U+E000 to U+FFFF.
  const rank = (half) => (half >= 0xe000 ? half - 0x800 : half >= 0xd800 ? half + 0x2000 : half);
  const compareText = (left, right) => {
    const length = Math.min(left.length, right.length);
    let index = 0;
    while (index < length && left.charCodeAt(index) === right.charCodeAt(index)) index += 1;
    if (index === length) return left.length - right.length;
    return rank(left.charCodeAt(index)) - rank(right.charCodeAt(index));
  };

  // The most units that a text can have is the limit of the engine, which refuses a longer one with
  // a `RangeError` that `panicText` turns into the panic of the program.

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

  // Whether a unit is white space of Unicode, all of which is one unit long.
  const spaceUnit = /\p{White_Space}/u;
  const spaceRun = /\p{White_Space}+/u;
  const letterUnit = /\p{Alphabetic}/u;
  const isSpace = (unit) => (unit < 128 ? unit === 32 || (unit >= 9 && unit <= 13) : spaceUnit.test(String.fromCharCode(unit)));

  // A call of `TextEncoder` or `TextDecoder` takes about a microsecond, which is most of the time for a
  // text of fewer units than this.
  const SHORT = 256;

  // Where `part` is last in `text`, or -1. `lastIndexOf` compares the whole part at each place, which takes long
  // if a long one almost fits everywhere. So for a long one, this goes from the end and never looks at a unit of
  // the text twice (Knuth, Morris, and Pratt).
  const lastPlace = (text, part) => {
    const { length } = part;
    if (length < 32) return text.lastIndexOf(part);
    const unit = (index) => part.charCodeAt(length - 1 - index);
    // How many of the last units of the part are found again right before each place in it.
    const again = [0];
    for (let index = 1, fits = 0; index < length; index += 1) {
      while (fits > 0 && unit(index) !== unit(fits)) fits = again[fits - 1];
      if (unit(index) === unit(fits)) fits += 1;
      again.push(fits);
    }
    let fits = 0;
    for (let index = text.length - 1; index >= 0; index -= 1) {
      const here = text.charCodeAt(index);
      while (fits > 0 && here !== unit(fits)) fits = again[fits - 1];
      if (here === unit(fits)) fits += 1;
      if (fits === length) return index;
    }
    return -1;
  };

  // How many bytes `text` has in UTF-8. Each half of a character above U+FFFF counts for two.
  let textEncoder;
  let byteBuffer = new Uint8Array(0);
  const byteLength = (text) => {
    if (text.length >= SHORT) {
      textEncoder ??= new TextEncoder();
      const needed = text.length * 3;
      if (byteBuffer.length < needed) byteBuffer = new Uint8Array(needed);
      return textEncoder.encodeInto(text, byteBuffer).written;
    }
    let bytes = text.length;
    for (let index = 0; index < text.length; index += 1) {
      const unit = text.charCodeAt(index);
      if (unit >= 0x80) bytes += unit < 0x800 || (unit >= 0xd800 && unit <= 0xdfff) ? 1 : 2;
    }
    return bytes;
  };

  // The bytes of `text` in UTF-8. An array of what `TextEncoder` gives takes three times as long.
  const toBytes = (text) => {
    const bytes = [];
    const length = text.length;
    for (let at = 0; at < length; at += 1) {
      const code = text.charCodeAt(at);
      if (code < 0x80) {
        bytes.push(code);
      } else if (code < 0x800) {
        bytes.push(0xc0 | (code >> 6), 0x80 | (code & 63));
      } else if (code >= 0xd800 && code <= 0xdbff && at + 1 < length) {
        const low = text.charCodeAt(at + 1);
        if (low >= 0xdc00 && low <= 0xdfff) {
          const point = ((code - 0xd800) << 10) + (low - 0xdc00) + 0x10000;
          bytes.push(
            0xf0 | (point >> 18),
            0x80 | ((point >> 12) & 63),
            0x80 | ((point >> 6) & 63),
            0x80 | (point & 63),
          );
          at += 1;
        } else {
          bytes.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
        }
      } else {
        bytes.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 63), 0x80 | (code & 63));
      }
    }
    return bytes;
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

  let strictDecoder;
  const decodeStrict = (bytes) => {
    strictDecoder ??= new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
    return strictDecoder.decode(bytes);
  };
  Object.assign(exported, {
    quote_character: (value) => `'${value === '"' ? value : value === "'" ? "\\'" : quote(value).slice(1, -1)}'`,
    char_code: (character) => character.codePointAt(0),
    char_is_letter: (character) => letterUnit.test(character),
    char_from_code: (code) =>
      code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)
        ? { tag: "None" }
        : { tag: "Some", _0: String.fromCodePoint(code) },
    byte_length: byteLength,
    text_chars: (text) => Array.from(text),
    text_from_chars: (characters) => characters.join(""),
    text_bytes: toBytes,
    text_from_bytes: (bytes) => {
      if (bytes.length < SHORT && bytes.every((byte) => byte < 0x80)) {
        return { tag: "Some", _0: String.fromCharCode(...bytes) };
      }
      try {
        return { tag: "Some", _0: decodeStrict(Uint8Array.from(bytes)) };
      } catch {
        return { tag: "None" };
      }
    },
    text_from_bytes_part: (bytes, from, to) => {
      const start = Math.max(0, Math.min(bytes.length, from));
      const end = Math.max(start, Math.min(bytes.length, to));
      if (end - start < SHORT) {
        let text = "";
        let ascii = true;
        for (let at = start; at < end; at += 1) {
          const byte = bytes[at];
          if (byte >= 0x80) {
            ascii = false;
            break;
          }
          text += String.fromCharCode(byte);
        }
        if (ascii) return { tag: "Some", _0: text };
      }
      const part = new Uint8Array(end - start);
      for (let at = start; at < end; at += 1) part[at - start] = bytes[at];
      try {
        return { tag: "Some", _0: decodeStrict(part) };
      } catch {
        return { tag: "None" };
      }
    },
    // Text is well-formed UTF-16 here, so a part is found only at whole characters.
    text_contains: (text, part) => text.includes(part),
    text_starts_with: (text, start) => text.startsWith(start),
    text_ends_with: (text, end) => text.endsWith(end),
    text_find: (text, part) => text.indexOf(part),
    text_rfind: (text, part) => text.lastIndexOf(part),
    text_split: (text, separator) => text.split(separator),
    text_split_first: (text, separator) => {
      const at = text.indexOf(separator);
      return at < 0 ? [text] : [text.slice(0, at), text.slice(at + separator.length)];
    },
    text_lines: (text) => {
      const pieces = text.split("\n");
      const last = pieces.pop();
      for (let at = 0; at < pieces.length; at += 1) {
        const line = pieces[at];
        if (line.endsWith("\r")) pieces[at] = line.slice(0, -1);
      }
      if (last !== "") pieces.push(last);
      return pieces;
    },
    text_split_last: (text, separator) => {
      const at = lastPlace(text, separator);
      return at < 0 ? [text] : [text.slice(0, at), text.slice(at + separator.length)];
    },
    // White space is what Unicode calls so. `trim` of JavaScript removes U+FEFF too, and leaves U+0085.
    text_words: (text) => {
      const pieces = text.split(spaceRun);
      let kept = 0;
      for (let at = 0; at < pieces.length; at += 1) {
        const piece = pieces[at];
        if (piece !== "") {
          pieces[kept] = piece;
          kept += 1;
        }
      }
      pieces.length = kept;
      return pieces;
    },
    text_trim_start: (text) => {
      let start = 0;
      while (start < text.length && isSpace(text.charCodeAt(start))) start += 1;
      return text.slice(start);
    },
    text_trim_end: (text) => {
      let end = text.length;
      while (end > 0 && isSpace(text.charCodeAt(end - 1))) end -= 1;
      return text.slice(0, end);
    },
    text_trim: (text) => {
      let start = 0;
      while (start < text.length && isSpace(text.charCodeAt(start))) start += 1;
      let end = text.length;
      while (end > start && isSpace(text.charCodeAt(end - 1))) end -= 1;
      return text.slice(start, end);
    },
    // A function, because `$&` in a text would stand for what was found.
    text_replace: (text, part, replacement) => text.replaceAll(part, () => replacement),
    text_join: (separator, parts) => parts.join(separator),
    text_repeat: (text, count) => text.repeat(count),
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
    text_pad_end: (text, count, fill) => {
      const length = textCount(text);
      if (length >= count) return text;
      return text + fill.repeat(count - length);
    },
    // Positions in units of 16 bits, for the readers of `std/encoding` (PRG-140).
    text_units: (text) => text.length,
    text_unit: (text, at) => (at < text.length ? text.charCodeAt(at) : 0xffffffff),
    text_part: (text, from, to) => (from < to ? text.slice(from, to) : ""),
    text_until: (text, at, marks) => {
      const length = text.length;
      if (marks.length === 1) {
        const mark = marks.charCodeAt(0);
        while (at < length) {
          const code = text.charCodeAt(at);
          if (code < 32 || code === mark) break;
          at += 1;
        }
      } else if (marks.length === 2) {
        const first = marks.charCodeAt(0);
        const second = marks.charCodeAt(1);
        while (at < length) {
          const code = text.charCodeAt(at);
          if (code < 32 || code === first || code === second) break;
          at += 1;
        }
      } else {
        while (at < length) {
          const code = text.charCodeAt(at);
          if (code < 32 || marks.includes(text[at])) break;
          at += 1;
        }
      }
      return Math.min(at, length);
    },
    text_stands_at: (text, at, other) => text.startsWith(other, at),
    text_without_start: (text, start) => text.slice(start.length),
    text_without_end: (text, end) => text.slice(0, text.length - end.length),
    compareText,
  });

  // part: coding needs: core
  // Bytes as text and back, and the escapes of addresses and of HTML.
  const hexDigits = Array.from({ length: 256 }, (_, byte) => byte.toString(16).padStart(2, "0"));

  // The text that the `%` codes of a text stand for. A row of them is read at once, because several can stand for one
  // character. With `fatal`, bytes that are no UTF-8 end it.
  const percentCodes = /(?:%[0-9A-Fa-f]{2})+/g;
  const looseDecoder = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true });
  const fatalDecoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
  const withoutCodes = (text, fatal) =>
    text.replace(percentCodes, (codes) => {
      const bytes = Uint8Array.from(codes.slice(1).split("%"), (code) => Number.parseInt(code, 16));
      return (fatal ? fatalDecoder : looseDecoder).decode(bytes);
    });
  const base64Text = /^(?:[A-Za-z0-9+/]*|[A-Za-z0-9_-]*)={0,2}$/;
  const hexText = /^(?:[0-9A-Fa-f]{2})*$/;
  const percentSigns = /[^A-Za-z0-9]/gu;
  const htmlSpecial = /[&<>"']/g;
  const htmlEscapes = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  const htmlEscape = (character) => htmlEscapes[character];

  // The six bits of a letter of either alphabet of base64.
  const base64Bits = (code) => {
    if (code >= 97) return code - 71;
    if (code === 95) return 63;
    if (code >= 65) return code - 65;
    if (code >= 48) return code + 4;
    return code === 47 ? 63 : 62;
  };

  Object.assign(exported, {
    bytes_to_base64: (bytes, isForUrl) => {
      let characters = "";
      for (const byte of bytes) characters += String.fromCharCode(byte);
      const text = btoa(characters);
      if (!isForUrl) return text;
      return text.replace(/=+$/, "").replace(/\+/g, "-").replace(/\//g, "_");
    },
    bytes_from_base64: (text) => {
      const fill = text.endsWith("==") ? 2 : text.endsWith("=") ? 1 : 0;
      const length = text.length - fill;
      if (fill > 0 && text.length % 4 !== 0) return { tag: "None" };
      if (length % 4 === 1 || !base64Text.test(text)) return { tag: "None" };
      const bytes = [];
      let bits = 0;
      let count = 0;
      for (let at = 0; at < length; at += 1) {
        bits = (bits << 6) | base64Bits(text.charCodeAt(at));
        count += 6;
        if (count >= 8) {
          count -= 8;
          bytes.push(bits >> count);
          bits &= (1 << count) - 1;
        }
      }
      // Bits at the end that no byte has are 0.
      return bits === 0 ? { tag: "Some", _0: bytes } : { tag: "None" };
    },
    bytes_to_hex: (bytes) => {
      let text = "";
      for (const byte of bytes) text += hexDigits[byte];
      return text;
    },
    bytes_from_hex: (text) => {
      if (!hexText.test(text)) return { tag: "None" };
      const bytes = [];
      const value = (code) => (code < 58 ? code - 48 : (code & 31) + 9);
      for (let at = 0; at < text.length; at += 2) {
        bytes.push(value(text.charCodeAt(at)) * 16 + value(text.charCodeAt(at + 1)));
      }
      return { tag: "Some", _0: bytes };
    },
    text_to_percent: (text, signs) =>
      text.replace(percentSigns, (character) => {
        if (character >= "\u0080") return encodeURIComponent(character);
        if (signs.includes(character)) return character;
        return `%${hexDigits[character.charCodeAt(0)].toUpperCase()}`;
      }),
    text_from_percent: (text, plus) =>
      withoutCodes(plus === 43 ? text : text.replaceAll("+", String.fromCharCode(plus)), false),
    text_from_percent_exactly: (text) => {
      try {
        return { tag: "Some", _0: withoutCodes(text, true) };
      } catch {
        return { tag: "None" };
      }
    },
    text_to_html: (text) => text.replace(htmlSpecial, htmlEscape),
    text_html_plain: (text) => {
      let index = 0;
      while (index < text.length) {
        const lt = text.indexOf("<", index);
        if (lt < 0) return true;
        const after = lt + 1;
        if (after >= text.length) return false;
        const code = text.charCodeAt(after);
        if (code === 33 || code === 63) {
          if (code === 33 && text.startsWith("!--", after)) return false;
          const close = text.indexOf(">", after + 1);
          if (close < 0) return false;
          index = close + 1;
          continue;
        }
        const closing = code === 47;
        let start = after;
        if (closing) {
          start += 1;
          if (start >= text.length) return false;
          const letter = text.charCodeAt(start);
          if (!(letter >= 65 && letter <= 90 || letter >= 97 && letter <= 122)) return false;
        } else if (!(code >= 65 && code <= 90 || code >= 97 && code <= 122)) {
          return false;
        }
        let end = start;
        while (end < text.length) {
          const unit = text.charCodeAt(end);
          if (unit < 32 || unit === 32 || unit === 34 || unit === 39 || unit === 60 || unit === 61 || unit === 62 || unit === 47) break;
          end += 1;
        }
        if (end >= text.length || text.charCodeAt(end) !== 62) return false;
        if (!closing && end - start >= 5 && end - start <= 6) {
          const name = text.slice(start, end).toLowerCase();
          if (name === "script" || name === "style") return false;
        }
        index = end + 1;
      }
      return true;
    },
    digits_in_base: (number, base) => number.toString(base),
    digits_in_base_signed: (number, base, negative) =>
      (negative ? "-" : "") + number.toString(base),
    number_with_point: (digits, places) => {
      const big = typeof digits === "bigint";
      const negative = digits < (big ? 0n : 0);
      const size = negative ? -digits : digits;
      const text = size.toString();
      const count = Number(places);
      if (count === 0) return (negative ? "-" : "") + text;
      const padded = text.padStart(count + 1, "0");
      const point = padded.length - count;
      return (negative ? "-" : "") + padded.slice(0, point) + "." + padded.slice(point);
    },
  });

  // part: json needs: core, decimals
  // The escapes of a string of JSON, as `std/encoding/json` writes it.
  const jsonHex = "0123456789abcdef";
  const jsonEscaped = (text) => {
    let out = "";
    let start = 0;
    for (let at = 0; at < text.length; at += 1) {
      const code = text.charCodeAt(at);
      let escape;
      if (code === 34) escape = '\\"';
      else if (code === 92) escape = "\\\\";
      else if (code === 10) escape = "\\n";
      else if (code === 13) escape = "\\r";
      else if (code === 9) escape = "\\t";
      else if (code < 32) escape = `\\u00${jsonHex[code >> 4]}${jsonHex[code & 15]}`;
      else continue;
      out += text.slice(start, at) + escape;
      start = at + 1;
    }
    return start === 0 ? text : out + text.slice(start);
  };

  // A `Value` of `std/encoding` as text without spaces.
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
          if (number.tag === "Written") parts.push(number._0);
          else if (number.tag === "Whole") parts.push(String(number._0));
          else if (Number.isFinite(number._0)) parts.push(floatText(number._0));
          else parts.push(`"${floatText(number._0)}"`);
          break;
        }
        case "Bytes": {
          // `btoa` takes characters, and not too many can go into one call of `fromCharCode`.
          const characters = [];
          for (const byte of value._0) characters.push(String.fromCharCode(byte));
          parts.push(`"${btoa(characters.join(""))}"`);
          break;
        }
        case "Text":
        case "Moment":
          parts.push(`"${jsonEscaped(value._0)}"`);
          break;
        case "List": {
          parts.push("[");
          const items = value._0;
          for (let at = 0; at < items.length; at += 1) {
            if (at > 0) parts.push(",");
            write(items[at]);
          }
          parts.push("]");
          break;
        }
        default: {
          parts.push("{");
          const fields = value._0;
          for (let at = 0; at < fields.length; at += 1) {
            if (at > 0) parts.push(",");
            const field = fields[at];
            parts.push(`"${jsonEscaped(field[0])}":`);
            write(field[1]);
          }
          parts.push("}");
        }
      }
    };
    write(json);
    return parts.join("");
  };

  Object.assign(exported, {
    text_json_escaped: jsonEscaped,
    json_text: jsonText,
    text_append_json_escaped: (text, value) => text + '"' + jsonEscaped(value) + '"',
  });

  // part: regex needs: core
  // Regular expressions (PRG-51). On JavaScript only the part whose meaning is the same as the
  // crate `regex` works: a pattern between `^` and `$`, with characters, exact classes, dot,
  // groups and at most one of `*`, `+`, and `?`, and no `|` or `{}`. A `\` only stands before a sign or
  // a space that means itself then, or before `u{}`, as in what the library makes of a text in a
  // pattern. Any other pattern says that only the native target has it.
  const regexBrowser = (pattern) => {
    const chars = Array.from(pattern);
    if (chars[0] !== "^" || chars[chars.length - 1] !== "$") return null;
    let at = 1;
    let repeats = 0;
    const names = [];
    const isRangeChar = (character) => /^[A-Za-z0-9]$/.test(character);
    const literal = (character) => `\\u{${character.codePointAt(0).toString(16)}}`;
    // The character after a `\` that means itself. `\<` and `\>` are the ends of a word.
    const parseEscape = () => {
      if (/^[ !-/:;=?@[-`{-~]$/.test(chars[at + 1])) {
        at += 2;
        return literal(chars[at - 1]);
      }
      const [found, code] = /^\\u\{([0-9A-Fa-f]{1,6})\}/.exec(chars.slice(at, at + 10).join("")) ?? [];
      const number = Number.parseInt(code, 16);
      if (found === undefined || number > 0x10ffff || (number >= 0xd800 && number < 0xe000)) return null;
      at += found.length;
      return `\\u{${code}}`;
    };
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
        // Two of the last three are a sign of their own.
        if ("[^-&~".includes(character)) return null;
        if (character === "\\") {
          const escaped = parseEscape();
          if (escaped === null) return null;
          body += escaped;
        } else if (isRangeChar(character)) {
          const end = chars[at + 2];
          if (chars[at + 1] === "-" && end !== undefined) {
            if (!isRangeChar(end) || character.charCodeAt(0) > end.charCodeAt(0)) return null;
            body += `${character}-${end}`;
            at += 3;
          } else {
            body += character;
            at += 1;
          }
        } else {
          body += literal(character);
          at += 1;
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
      if (character === "\\") {
        const escaped = parseEscape();
        return escaped === null ? null : { text: escaped, group: false };
      }
      if ("|{}]*+?^$)".includes(character) || character === undefined) return null;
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
  const regexNotHere =
    "in JavaScript, a pattern starts with `^`, ends with `$`, and has between them only characters, classes " +
    "such as `[0-9]`, `.`, groups, and at most one `*`, `+`, or `?`; only the native target has all others";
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
  // A pattern here is between `^` and `$`, so it has one match at most.
  const regexMatch = (pattern, text) => {
    const built = regexBrowser(pattern);
    return built === null ? null : new RegExp(built.source, "du").exec(text);
  };
  const regexMatches = (pattern, text, most, between) => {
    const found = most > 0 ? regexMatch(pattern, text) : null;
    if (found === null) return [[], [between ? text : ""]];
    const places = [];
    const pieces = [between ? text.slice(0, found.index) : ""];
    for (const span of found.indices) {
      if (span === undefined) {
        places.push(-1n, -1n);
        pieces.push("");
      } else {
        places.push(BigInt(regexPlace(text, span[0])), BigInt(regexPlace(text, span[1])));
        pieces.push(text.slice(span[0], span[1]));
      }
    }
    pieces.push(between ? text.slice(found.index + found[0].length) : "");
    return [places, pieces];
  };
  const regexGroupNames = (pattern) => {
    const built = regexBrowser(pattern);
    return built === null ? [] : built.names;
  };

  Object.assign(exported, {
    regex_valid: regexValid,
    regex_is_match: (pattern, text) => regexMatch(pattern, text) !== null,
    regex_matches: regexMatches,
    regex_group_names: regexGroupNames,
  });

  // part: zones needs: core
  // Time zones, from the database of the browser (PRG-58). A format of it is slow to make, so each
  // zone keeps its own.
  const zoneFormats = new Map();
  // How the database writes the second name of a zone. A browser takes a name in any letters, and only says
  // how the first one is written. It also takes `PST` and others that no database has.
  const SECOND_NAME = new RegExp(
    "^(?:(?:Africa|America|Antarctica|Arctic|Asia|Atlantic|Australia|Brazil|Canada|Chile|Europe|Indian|Mexico|Pacific|US)" +
      "(?:[/_-](?:[A-Z][a-z]+|au|es|of|IN|ACT|LHI|NSW|McMurdo|DumontDUrville|ComodRivadavia|DeNoronha|EasterIsland|Baja[A-Z][a-z]+))+" +
      "|Etc/(?:GMT(?:0|[+-]\\d\\d?)?|UCT|UTC|Greenwich|Universal|Zulu)" +
      "|CET|CST6CDT|Cuba|EET|EST(?:5EDT)?|Egypt|Eire|GB(?:-Eire)?|GMT(?:[+-]?0)?|Greenwich|HST|Hongkong|Iceland|Iran|Israel" +
      "|Jamaica|Japan|Kwajalein|Libya|MET|MST(?:7MDT)?|NZ(?:-CHAT)?|Navajo|PRC|PST8PDT|Poland|Portugal|ROC|ROK|Singapore" +
      "|Turkey|UCT|UTC|Universal|W-SU|WET|Zulu)$",
  );
  const zoneFormat = (name) => {
    const known = zoneFormats.get(name);
    // `+01:00` and `SystemV/PST8` are zones for a browser too.
    if (known !== undefined || !/^(?!SystemV)[A-Z]/.test(name)) return known;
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
    const found = format.resolvedOptions().timeZone;
    if (found !== name && (found.toLowerCase() === name.toLowerCase() || !SECOND_NAME.test(name))) return undefined;
    zoneFormats.set(name, format);
    return format;
  };
  // The last second that a `Date` can hold in every zone. Times after it are looked up in an earlier
  // year of the same form: the calendar, with its days of the week, is the same again after 400 years.
  const LAST_SECOND = 8_640_000_000_000n - 86_400n;
  const SECONDS_OF_400_YEARS = 146_097n * 86_400n;
  const zoneOffset = (name, seconds) => {
    const format = zoneFormat(name);
    if (format === undefined) return 0n;
    let at = seconds < -LAST_SECOND ? -LAST_SECOND : seconds;
    if (at > LAST_SECOND) at -= ((at - LAST_SECOND) / SECONDS_OF_400_YEARS + 1n) * SECONDS_OF_400_YEARS;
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
    // The list of the browser can leave out UTC.
    zone_names: () => [...new Set([...Intl.supportedValuesOf("timeZone"), "UTC"])].sort(),
    zone_offset: zoneOffset,
  });

  // part: arrays needs: core
  const MOST_ELEMENTS = 268435452;
  const checkedPosition = (array, position, place) => {
    if (position < array.length) return position;
    const count = array.length === 1 ? "1 element" : `${array.length} elements`;
    return panicAt(`there is no element at position ${position} in an array with ${count}`, place);
  };

  // A function that compares two values as JavaScript wants it. `compare` of numbers and texts has one,
  // which makes no `Ordering`.
  const signBy = (compare) =>
    compare.sign ??
    ((left, right) => {
      const order = compare(left, right).tag;
      return order === "Less" ? -1 : order === "Greater" ? 1 : 0;
    });

  // The arrays that only one variable can reach, which may therefore be changed in place
  // (EXP-07). The compiler takes an array out with `array_share` whenever the variable gives it to
  // someone else. The arrays themselves stay as they are, so foreign code sees nothing of this.
  // An array that was taken out has `false` here. V8 never makes the table of a `WeakMap` or `WeakSet`
  // smaller, and goes through all of it after every few calls of `delete`: once 20,000 arrays were in
  // it, each call took 35 microseconds, for as long as the page was open.
  const owned = new WeakMap();
  const owning = (copy) => {
    owned.set(copy, true);
    return copy;
  };
  // Arrays that the program shares as constants. They never change: whoever changes one copies it first.
  const constant = new WeakSet();

  // The arrays in fields of records in an array with the mark, which may be changed in place
  // while that outer array keeps the mark: each is noted with a value that stands for the outer
  // array (EXP-07). A note with the outer array itself would keep every old outer array alive
  // through the arrays that came from it. `array_release` takes a note away.
  // An array with fewer than NOTED elements gets no note: a copy of it costs less than looking for one.
  const NOTED = 8;
  const tokens = new WeakMap();
  const held = new WeakMap();
  const isHeld = (array, outer) => {
    const token = tokens.get(outer);
    return token !== undefined && held.get(array) === token && owned.get(outer);
  };
  const holding = (copy, outer) => {
    if (!owned.get(outer)) return copy;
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
      if (constant.has(array)) return owning([...array, element]);
      array.push(element);
      return array;
    },
    array_repeat: (element, count) => {
      if (count > MOST_ELEMENTS) panic("the array is too large");
      if (count === 0) return [];
      return owning(new Array(count).fill(element));
    },
    array_constant: (array) => {
      constant.add(array);
      return array;
    },
    array_push: (array, element) => {
      const copy = array.slice();
      copy.push(element);
      return copy;
    },
    array_reverse: (array) => array.toReversed(),
    array_slice: (array, from, to) => array.slice(from, to),
    array_take: (array, count) => array.slice(0, count),
    array_share: (array) => {
      if (owned.get(array)) owned.set(array, false);
      return array;
    },
    array_push_owned: (array, element) => {
      if (!owned.get(array)) return owning([...array, element]);
      array.push(element);
      return array;
    },
    array_with_owned: (array, position, value, place) => {
      const at = checkedPosition(array, position, place);
      if (!owned.get(array)) return owning(array.with(at, value));
      array[at] = value;
      return array;
    },
    array_concat_owned: (array, others) => {
      if (!owned.get(array)) return owning(array.concat(others));
      for (let at = 0; at < others.length; at += 1) array.push(others[at]);
      return array;
    },
    array_concat_range: (array, others, from, to) => {
      const start = Math.max(0, Math.min(others.length, from));
      const end = Math.max(start, Math.min(others.length, to));
      if (end === start) return array;
      const changed = owned.get(array) ? array : owning(array.slice());
      for (let at = start; at < end; at += 1) changed.push(others[at]);
      return changed;
    },
    array_flatten: (array) => {
      let length = 0;
      for (const inner of array) length += inner.length;
      if (length > MOST_ELEMENTS) panic("the array is too large");
      return owning(array.flat());
    },
    array_take_owned: (array, count) => {
      if (!owned.get(array)) return owning(array.slice(0, count));
      if (count < array.length) array.length = count;
      return array;
    },
    array_insert: (array, position, element) => {
      const copy = array.slice();
      copy.splice(position, 0, element);
      return copy;
    },
    array_insert_owned: (array, position, element) => {
      const changed = owned.get(array) ? array : owning(array.slice());
      changed.splice(position, 0, element);
      return changed;
    },
    array_remove: (array, position) => {
      const copy = array.slice();
      copy.splice(position, 1);
      return copy;
    },
    array_remove_owned: (array, position) => {
      const changed = owned.get(array) ? array : owning(array.slice());
      changed.splice(position, 1);
      return changed;
    },
    array_places: (array, compare, descending) => {
      const sign = signBy(compare);
      const places = new Array(array.length);
      for (let at = 0; at < array.length; at += 1) places[at] = at;
      const order = descending
        ? (left, right) => sign(array[right], array[left])
        : (left, right) => sign(array[left], array[right]);
      return places.sort(order);
    },
    array_push_held: (outer, array, element) => {
      if (array.length < NOTED) return [...array, element];
      if (!isHeld(array, outer)) return holding([...array, element], outer);
      array.push(element);
      return array;
    },
    array_with_held: (outer, array, position, value, place) => {
      const at = checkedPosition(array, position, place);
      if (array.length < NOTED) return array.with(at, value);
      if (!isHeld(array, outer)) return holding(array.with(at, value), outer);
      array[at] = value;
      return array;
    },
    array_concat_held: (outer, array, others) => {
      if (array.length < NOTED) return array.concat(others);
      if (!isHeld(array, outer)) return holding(array.concat(others), outer);
      for (const element of others) array.push(element);
      return array;
    },
    array_release: (array) => {
      if (held.get(array)) held.set(array, undefined);
      return array;
    },
    array_sort_by: (array, compare, descending) => {
      const sign = signBy(compare);
      return array.toSorted((left, right) => (descending ? sign(right, left) : sign(left, right)));
    },
    array_sort_by_owned: (array, compare, descending) => {
      const sign = signBy(compare);
      const sorter = (left, right) => (descending ? sign(right, left) : sign(left, right));
      if (owned.get(array) && compare.sign) {
        array.sort(sorter);
        return array;
      }
      return owning(array.toSorted(sorter));
    },
    array_sort_by_keys: (array, keys, compare, descending) => {
      const sign = signBy(compare);
      const places = Array.from(array.keys()).toSorted((left, right) =>
        descending ? sign(keys[right], keys[left]) : sign(keys[left], keys[right]),
      );
      return places.map((place) => array[place]);
    },
    array_sort_by_keys_owned: (array, keys, compare, descending) => {
      const sign = signBy(compare);
      const places = Array.from(array.keys()).toSorted((left, right) =>
        descending ? sign(keys[right], keys[left]) : sign(keys[left], keys[right]),
      );
      if (owned.get(array) && compare.sign) {
        const sorted = places.map((place) => array[place]);
        for (let at = 0; at < array.length; at += 1) array[at] = sorted[at];
        return array;
      }
      return owning(places.map((place) => array[place]));
    },
    array_from_list: (list) => {
      const array = [];
      for (let rest = list; rest.tag === "Link"; rest = rest._1) array.push(rest._0);
      return array;
    },
    array_from_list_reversed: (list) => {
      let length = 0;
      for (let rest = list; rest.tag === "Link"; rest = rest._1) length += 1;
      const array = new Array(length);
      let position = length;
      for (let rest = list; rest.tag === "Link"; rest = rest._1) {
        position -= 1;
        array[position] = rest._0;
      }
      return array;
    },

  });

  // part: maps needs: arrays, core
  // The trees of sorted maps and sets (decision 0079), as `std/core/sorted_map` declares them. A `Map` and a
  // `Set` have the same ones here (decision 0115), and nobody can see that native programs find their keys by
  // hashes. `Leaf` has keys and
  // values, and `Branch` a key for each child and the children. A place is a number: the lowest bit says
  // whether the key is there, six bits are the position in the leaf, and each five bits after them the
  // position of the child in a branch, first in the root. `runtime/crates/asterion-runtime-values/src/maps`
  // does the same for native programs.
  const WIDTH = 32;
  const FEW = WIDTH / 4;
  const positionIn = (place) => (place % 128) >> 1;
  const pathOf = (place) => Math.floor(place / 128);
  const childOf = (path) => path % WIDTH;
  const belowOf = (path) => Math.floor(path / WIDTH);

  // How many keys, from `from` on, are not larger than `key`, or the position of an equal one, as a
  // number below 0 with all its bits turned.
  const searchKeys = (keys, from, key, sign) => {
    let low = from;
    let high = keys.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      const order = sign(key, keys[middle]);
      if (order < 0) high = middle;
      else if (order > 0) low = middle + 1;
      else return ~middle;
    }
    return low;
  };
  // The same for numbers. A loop that calls nothing takes half the time, and most keys are numbers or texts.
  const searchNumbers = (keys, from, key) => {
    let low = from;
    let high = keys.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      const other = keys[middle];
      if (key < other) high = middle;
      else if (key > other) low = middle + 1;
      else return ~middle;
    }
    return low;
  };
  const mapFind = (map, key, compare) => {
    const sign = signBy(compare);
    // `NaN` is a key as well, which `<` does not know. A comparison that knows it says that it is greater.
    const isWhole = typeof key === "number" && compare.sign?.(Number.NaN, 0) === 0;
    const search = isWhole ? searchNumbers : searchKeys;
    let node = map.root;
    let path = 0;
    let scale = 128;
    while (node.tag === "Branch") {
      const found = search(node._0, 1, key, sign);
      const child = found < 0 ? ~found : found - 1;
      path += child * scale;
      scale *= WIDTH;
      node = node._1[child];
    }
    const found = search(node._0, 0, key, sign);
    return path + (found < 0 ? ~found * 2 + 1 : found * 2);
  };
  // The way to a place of another map can end at a branch, which is the answer then.
  const leafAt = (map, place) => {
    let node = map.root;
    for (let path = pathOf(place); node.tag === "Branch"; path = belowOf(path)) {
      const child = node._1[childOf(path)];
      if (child === undefined) break;
      node = child;
    }
    return node;
  };

  // A map that `owned` has can change in place, and with it each node that has its `owner`, which is an
  // object of its own for each such map. Others can reach the nodes with another one, or without one.
  const makeNode = (tag, keys, rest, owner) => ({ tag, _0: keys, _1: rest, owner });
  const ownNode = (node, owner) =>
    owner !== null && node.owner === owner ? node : makeNode(node.tag, node._0.slice(), node._1.slice(), owner);

  // Puts an entry into a node that can change, and gives the second half of it if it got too long. `isLast`
  // says whether the node is the last one of all that are as deep.
  const putIn = (node, place, path, key, value, owner, isLast) => {
    let added = positionIn(place);
    if (node.tag === "Leaf") {
      if (place % 2 === 1) {
        node._1[added] = value;
        return null;
      }
      node._0.splice(added, 0, key);
      node._1.splice(added, 0, value);
    } else {
      const child = childOf(path);
      node._1[child] = ownNode(node._1[child], owner);
      const isLastChild = isLast && child + 1 === node._1.length;
      const half = putIn(node._1[child], place, belowOf(path), key, value, owner, isLastChild);
      if (half === null) return null;
      added = child + 1;
      node._0.splice(added, 0, half._0[0]);
      node._1.splice(added, 0, half);
    }
    if (node._0.length <= WIDTH) return null;
    // Keys that come in their order would leave every node half empty. Anywhere else, a node with one key
    // would stay one, because the keys after it go to the next.
    const at = isLast && added === WIDTH ? WIDTH : WIDTH / 2;
    return makeNode(node.tag, node._0.splice(at), node._1.splice(at), owner);
  };
  const putRoot = (map, place, key, value, owner) => {
    const root = ownNode(map.root, owner);
    const half = putIn(root, place, pathOf(place), key, value, owner, true);
    return half === null ? root : makeNode("Branch", [root._0[0], half._0[0]], [root, half], owner);
  };

  // Puts a child of a branch that can change together with the one after it, or gives both the same number
  // of keys if that would be too many for one.
  const joinNodes = (branch, position, owner) => {
    const [first, second] = [ownNode(branch._1[position], owner), branch._1[position + 1]];
    const keys = second._0.slice();
    // The first key of a branch can be any smaller one, but between others it has to be the right one.
    if (keys.length > 0) keys[0] = second.tag === "Branch" ? branch._0[position + 1] : keys[0];
    first._0.push(...keys);
    first._1.push(...second._1);
    branch._1[position] = first;
    if (first._0.length <= WIDTH) {
      branch._0.splice(position + 1, 1);
      branch._1.splice(position + 1, 1);
      return;
    }
    const half = first._0.length >> 1;
    const other = makeNode(first.tag, first._0.splice(half), first._1.splice(half), owner);
    branch._1[position + 1] = other;
    branch._0[position + 1] = other._0[0];
  };
  const removeFrom = (node, place, path, owner) => {
    if (node.tag === "Leaf") {
      node._0.splice(positionIn(place), 1);
      node._1.splice(positionIn(place), 1);
      return;
    }
    const child = childOf(path);
    node._1[child] = ownNode(node._1[child], owner);
    removeFrom(node._1[child], place, belowOf(path), owner);
    const left = node._1[child]._0.length;
    if (left < FEW && node._0.length > 1) {
      joinNodes(node, child === 0 ? 0 : child - 1, owner);
    } else if (left === 0) {
      node._0.splice(child, 1);
      node._1.splice(child, 1);
    }
  };
  const removeRoot = (map, place, owner) => {
    let root = ownNode(map.root, owner);
    removeFrom(root, place, pathOf(place), owner);
    while (root.tag === "Branch" && root._1.length <= 1) root = root._1[0] ?? makeNode("Leaf", [], [], owner);
    return root;
  };

  // The map itself with another root, if only one variable can reach it, or else a new one that only one
  // variable can reach.
  const changedMap = (map, more, change) => {
    if (owned.get(map)) {
      map.root = change(map.owner);
      map.count += more;
      return map;
    }
    const owner = {};
    return owning({ root: change(owner), count: map.count + more, owner });
  };

  // The tree for keys that are in their order.
  const treeOf = (keys, values) => {
    const cut = (all) => {
      const parts = [];
      for (let from = 0; from < all.length; from += WIDTH) parts.push(all.slice(from, from + WIDTH));
      return parts;
    };
    const rests = cut(values);
    let nodes = cut(keys).map((part, at) => makeNode("Leaf", part, rests[at]));
    while (nodes.length > 1) {
      nodes = cut(nodes).map((part) => makeNode("Branch", part.map((node) => node._0[0]), part));
    }
    return { root: nodes[0] ?? makeNode("Leaf", [], []), count: keys.length };
  };
  const leavesOf = (node) => (node.tag === "Leaf" ? [node] : node._1.flatMap(leavesOf));

  const entriesOf = (map) => {
    // Each branch joins what its children have, which is much faster than one element after another.
    const joined = (node, field) =>
      node.tag === "Leaf" ? node[field] : [].concat(...node._1.map((child) => joined(child, field)));
    // The arrays of a leaf can still change with the map, so nobody else gets them.
    const own = (field) => (map.root.tag === "Leaf" ? map.root[field].slice() : joined(map.root, field));
    return { keys: own("_0"), values: own("_1") };
  };

  Object.assign(exported, {
    map_new: treeOf,
    map_collect: (keys, values, compare) => {
      const sign = signBy(compare);
      const places = keys.map((_, place) => place).sort((one, other) => sign(keys[one], keys[other]));
      const own = [];
      const last = [];
      for (const place of places) {
        // Equal keys keep their order: the first key stays, and the last value.
        if (own.length === 0 || sign(own.at(-1), keys[place]) !== 0) {
          own.push(keys[place]);
          last.push(values[place]);
        } else {
          last[last.length - 1] = values[place];
        }
      }
      return treeOf(own, last);
    },
    map_like: (_, keys, values) => treeOf(keys, values),
    map_picked: (map, from) => {
      const { keys, values } = entriesOf(map);
      return treeOf(keys, values.map((position) => from[position]));
    },
    map_revalued: (map, values) => treeOf(entriesOf(map).keys, values),
    // A loop has one leaf at a time, and the others in their order.
    map_walk: (map) => {
      const leaves = leavesOf(map.root);
      return { leaves, at: 0, keys: leaves[0]._0, values: leaves[0]._1 };
    },
    map_walk_count: (walk) => walk.keys.length,
    map_walk_left: (walk) => walk.leaves.length - walk.at - 1,
    map_walk_key: (walk, position) => walk.keys[position],
    map_walk_value: (walk, position) => walk.values[position],
    map_walk_on: ({ leaves, at }) => {
      const next = leaves[at + 1];
      return { leaves, at: at + 1, keys: next._0, values: next._1 };
    },
    map_entries: entriesOf,
    map_unsorted: entriesOf,
    map_key: (map, place) => leafAt(map, place)._0[positionIn(place)],
    map_find: mapFind,
    map_value: (map, place) => leafAt(map, place)._1[positionIn(place)],
    // Nobody can tell here whether something else has the map, so the value stays in it.
    map_hold: (map) => map,
    map_take: (map, place) => leafAt(map, place)._1[positionIn(place)],
    map_leaf: leafAt,
    map_next_leaf: (map, place) => {
      let next = 0;
      let passed = 0;
      let scale = 128;
      let node = map.root;
      for (let path = pathOf(place); node.tag === "Branch"; path = belowOf(path)) {
        const child = childOf(path);
        if (child + 1 < node._1.length) next = passed + (child + 1) * scale + 1;
        passed += child * scale;
        scale *= WIDTH;
        node = node._1[child];
      }
      return next;
    },
    map_put: (map, place, key, value) => ({
      root: putRoot(map, place, key, value, null),
      count: map.count + (place % 2 === 1 ? 0 : 1),
    }),
    map_put_owned: (map, place, key, value) =>
      changedMap(map, place % 2 === 1 ? 0 : 1, (owner) => putRoot(map, place, key, value, owner)),
    map_without: (map, place) =>
      place % 2 === 1 ? { root: removeRoot(map, place, null), count: map.count - 1 } : map,
    map_without_owned: (map, place) =>
      place % 2 === 1 ? changedMap(map, -1, (owner) => removeRoot(map, place, owner)) : map,
  });

  // part: tasks needs: core, generators
  // `setTimeout` takes a signed 32-bit number of milliseconds.
  const MAX_WAIT = 2147483647n;
  const sleepCancelable = (micros, done) => {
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
    // A part of a millisecond counts as a whole one, because nobody wakes up too early.
    schedule((micros + 999n) / 1000n);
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
    // Ends the wait for deferred code after the first panic of a real scheduler (EFF-35).
    onPanic: null,
    limit: null,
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
    // Whether it was cancelled in deferred code, and stops where that ends.
    stopsAfterDefers: false,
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

  const scheduleTimer = (scheduler, micros, fire) => {
    const delay = micros < 0n ? 0n : micros;
    if (scheduler.isSim) {
      // The clock stops at the longest `Duration`.
      const latest = 2n ** 63n - 1n;
      const due = delay > latest - scheduler.now ? latest : scheduler.now + delay;
      const entry = { due, seq: scheduler.nextSeq, cancelled: false, fire };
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

  // Puts a task that goes on into the line: at its end, or at its start if it has not waited.
  const enqueue = (scheduler, task, front) => {
    if (front) pushFront(scheduler.ready, task);
    else pushBack(scheduler.ready, task);
  };

  const enqueueNext = (scheduler, task, value, front = false) => {
    if (task.state !== "waiting") return;
    task.state = "ready";
    task.nextKind = "next";
    task.nextInput = value;
    task.nextIsPanic = false;
    enqueue(scheduler, task, front);
  };

  const enqueueThrow = (scheduler, task, error, isPanic, front = false) => {
    if (task.state !== "waiting") return;
    task.state = "ready";
    task.nextKind = "throw";
    task.nextInput = error;
    task.nextIsPanic = isPanic;
    enqueue(scheduler, task, front);
  };

  const enqueueReturn = (scheduler, task, front = false) => {
    if (task.state !== "waiting") return;
    if (!task.started) {
      finishTask(scheduler, task, "cancelled", undefined, false);
      return;
    }
    task.state = "ready";
    task.nextKind = "return";
    task.nextInput = undefined;
    task.nextIsPanic = false;
    enqueue(scheduler, task, front);
  };

  // Whether a task that was cancelled stops where it is. Deferred code goes on to its end.
  const stopsNow = (task) =>
    task !== null && task.cancelRequested && !task.unwinding && task.deferDepth === 0;

  const cancelTask = (scheduler, task) => cancelAll(scheduler, [task]);

  // Cancels tasks, the last one first, each with the tasks of the scope that it waits for. This is a
  // loop, because scopes can be nested more deeply than there is room for calls.
  const cancelAll = (scheduler, tasks) => {
    while (tasks.length > 0) {
      const child = cancelOne(scheduler, tasks.pop());
      if (child !== null) for (const task of beginCancel(child)) tasks.push(task);
    }
  };

  // Cancels a task alone, and gives back the scope that it waits for, which is cancelled next.
  const cancelOne = (scheduler, task) => {
    if (task.state === "done" || task.unwinding) return null;
    task.cancelRequested = true;
    if (task.deferDepth > 0) {
      task.stopsAfterDefers = true;
      return null;
    }
    for (const close of taskClosers) close(task);
    if (task.state === "waiting") {
      if (task.childScope !== null) return task.childScope;
      if (task.onCancelWait !== null) {
        const stop = task.onCancelWait;
        task.onCancelWait = null;
        stop();
      }
      enqueueReturn(scheduler, task);
    } else if (task.state === "ready") {
      if (!task.started) {
        finishTask(scheduler, task, "cancelled", undefined, false);
        return null;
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
    return null;
  };

  // Whether a scope around the task was cancelled, which reaches the task in a moment. Nothing cancels
  // what runs in deferred code.
  const isStoppedFromOutside = (task) => {
    let around = task;
    while (around !== null && around.scope !== null) {
      if (around.deferDepth > 0) return false;
      if (around.scope.cancelling) return true;
      around = around.scope.parentTask;
    }
    return false;
  };

  // What a task gets that waits for `ended`, which has no result: it stops if it is about to be
  // cancelled as well. Otherwise it panics, because it would go on without a value, or end and nobody
  // would learn why (EFF-36).
  const withoutResult = (task, ended) => {
    if (isStoppedFromOutside(task)) {
      task.cancelRequested = true;
      task.nextKind = "return";
      return;
    }
    task.nextKind = "throw";
    task.nextInput = new Panic(
      `waited for a task that ${ended.status === "failed" ? "failed" : "was cancelled"}`,
    );
    task.nextIsPanic = true;
  };

  const asyncCancel = (task) => cancelTask(task.scheduler, task);

  const cancelScope = (scheduler, scope) => cancelAll(scheduler, beginCancel(scope));

  // Notes that a scope is cancelled, and gives back the tasks to cancel in it, the last one first.
  const beginCancel = (scope) => {
    if (scope.closed || scope.cancelling) return [];
    scope.cancelling = true;
    if (scope.cancelTimer !== null) {
      const stop = scope.cancelTimer;
      scope.cancelTimer = null;
      stop();
    }
    return [...scope.tasks].reverse();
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
    const cancelParent = stopsNow(parent);
    const front = !scope.suspended;
    if (scope.hasFailure) {
      if (cancelParent && !scope.failureIsPanic) {
        enqueueReturn(scheduler, parent, front);
      } else {
        enqueueThrow(scheduler, parent, scope.failure, scope.failureIsPanic, front);
      }
    } else if (cancelParent) {
      enqueueReturn(scheduler, parent, front);
    } else if (scope.isTimeout) {
      const value = scope.timedOut ? { tag: "None" } : { tag: "Some", _0: scope.bodyResult };
      enqueueNext(scheduler, parent, value, front);
    } else {
      enqueueNext(scheduler, parent, scope.bodyResult, front);
    }
  };

  // Gives the place of `holder` under `lock` to the first task that waits for one. The place is free
  // again however the body ended (EFF-47).
  const releaseLock = (lock, holder) => {
    lock.holders.delete(holder);
    while (lock.waiters.length > 0) {
      const waiter = lock.waiters.shift();
      if (waiter.state !== "waiting") continue;
      waiter.onCancelWait = null;
      if (stopsNow(waiter)) {
        enqueueReturn(waiter.scheduler, waiter);
        continue;
      }
      lock.holders.add(waiter);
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
      if (isPanic) scheduler.onPanic?.();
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
          if (stopsNow(waiter)) {
            enqueueReturn(scheduler, waiter);
          } else {
            enqueueNext(scheduler, waiter, valueOrError);
          }
        } else {
          enqueueNext(scheduler, waiter, undefined);
          withoutResult(waiter, task);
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

  // Ends the tasks below `task` that have not ended, without the rest of their deferred code, so
  // that a panic goes on from the scopes that wait for them. Skips those that got the panic already.
  const giveUpTasks = (scheduler, first) => {
    const left = [first];
    while (left.length > 0) {
      const task = left.pop();
      if (task.childScope !== null) {
        for (const child of [...task.childScope.tasks].reverse()) left.push(child);
      } else if (task !== scheduler.rootTask && !task.nextIsPanic) {
        finishTask(scheduler, task, "cancelled");
      }
    }
  };

  // Notes that a task waits for a promise of a foreign function, for what the end of the program says.
  const foreignWait = (req, isMain) => {
    const wait = { name: req.foreignName, isMain };
    if (req.foreignName !== undefined) foreignWaits.add(wait);
    return wait;
  };

  const handleRequest = (scheduler, task, req) => {
    if (stopsNow(task)) {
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
      task.onCancelWait = scheduleTimer(scheduler, req.micros, () => {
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
      task.onCancelWait = stop;
      scheduler.activePromises += 1;
      scheduler.stops.add(stop);
      const settle = (succeeded, value) => {
        if (!active) return;
        active = false;
        foreignWaits.delete(foreign);
        scheduler.activePromises -= 1;
        scheduler.stops.delete(stop);
        task.onCancelWait = null;
        if (stopsNow(task)) {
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
        if (lock.holders.size < lock.places) {
          lock.holders.add(task);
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
          finishTask(scheduler, task, "failed", new Panic("this scope has already ended: use it only while the function that got it runs"), true);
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
          withoutResult(task, target);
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
        const { micros, body, handlers } = req.data;
        const scope = createScope(scheduler, task, handlers, true);
        // Register the deadline before starting `body` so ties at the same time fire it first.
        scope.cancelTimer = scheduleTimer(scheduler, micros, () => {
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
    const left = scheduler.rootTask === null ? [] : [{ task: scheduler.rootTask, number: 0 }];
    while (left.length > 0) {
      const { task, number } = left.pop();
      if (task.childScope !== null) {
        const { bodyTask, tasks } = task.childScope;
        for (const child of [...tasks].reverse()) {
          left.push({ task: child, number: child === bodyTask ? number : child.number });
        }
      } else if (task.state === "waiting") {
        lines.push({ number, waitsFor: task.waitsFor });
      }
    }
    lines.sort((left, right) => left.number - right.number);
    const first = scheduler.isSim ? "the body of `async.simulated`" : "`main`";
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
      const stops = !task.unwinding || req === CANCEL_CHECK;
      if (task.cancelRequested && stops && task.deferDepth === 0) {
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

  // The milliseconds that a program waits for deferred code after a panic (EFF-35).
  const PANIC_LIMIT = 5000;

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
      globalThis.clearTimeout(scheduler.limit);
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
      globalThis.clearTimeout(scheduler.limit);
      for (const stop of [...scheduler.stops]) stop();
      closeAll();
    };
    const giveUp = () => {
      for (const stop of [...scheduler.stops]) stop();
      giveUpTasks(scheduler, root);
      pump();
    };
    scheduler.onPanic = () => {
      scheduler.limit ??= globalThis.setTimeout(giveUp, PANIC_LIMIT);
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
            const waiting =
              scheduler.activeTimers > 0 || scheduler.activePromises > 0 || scheduler.limit !== null;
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
        } else if (scheduler.activeTimers > 0 || scheduler.activePromises > 0) {
          return;
        } else if (scheduler.limit !== null) {
          // Nothing can wake the deferred code that is left.
          globalThis.setTimeout(giveUp, 0);
        } else {
          hasPanicked = true;
          reported = true;
          report({
            panic: `the program is stuck: every task waits, and nothing can wake one${waitLines(scheduler)}`,
          });
        }
      } finally {
        isRunning = false;
        pumping = false;
      }
    };
    scheduler.onTimer = () => pump();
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
  function* asyncTimeout(micros, body, handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    try {
      return yield new TaskOp(OP_TIMEOUT, scheduler, { micros, body, handlers });
    } catch (error) {
      throw passOn(error);
    }
  }
  const asyncChance = (handlers, asyncKey) =>
    handlers?.[asyncKey]?.[schedulerOf] === REAL ? BigInt(Math.floor(Math.random() * 1000001)) : 1000000n;
  const asyncLock = (places) => ({ places, holders: new Set(), waiters: [] });
  // Whether a task has a place already. The body of `async.scope` and `async.timeout` belongs to the
  // task that called it, and would wait for that one forever.
  const hasPlace = (lock, task) => {
    let holder = task;
    while (holder !== null && !lock.holders.has(holder)) {
      const { scope } = holder;
      holder = scope !== null && scope.bodyTask === holder ? scope.parentTask : null;
    }
    return holder !== null;
  };
  function* asyncLocked(lock, body, handlers, asyncKey) {
    const scheduler = handlers?.[asyncKey]?.[schedulerOf];
    if (scheduler === undefined) panic("a task cannot start here, because a `handle` around it answers the operations of `Async` itself");
    const task = currentTask;
    if (scheduler !== REAL && (task === null || task.scheduler !== scheduler)) {
      panic("a task cannot start here, because a `handle` around it answers the operations of `Async` itself");
    }
    if (hasPlace(lock, task)) panic("this task already has this lock, so it would wait for itself forever");
    try {
      // A task that gets a place at once goes on without its scheduler, unless it has to stop here.
      if (task !== null && !stopsNow(task) && lock.holders.size < lock.places) {
        lock.holders.add(task);
      } else {
        yield new TaskOp(OP_LOCK, scheduler === REAL ? (task?.scheduler ?? REAL) : scheduler, { lock });
      }
      return yield* call(body, handlers);
    } finally {
      const holder = currentTask;
      if (holder !== null && lock.holders.has(holder)) releaseLock(lock, holder);
    }
  }
  function* asyncLockedNow(lock, body, handlers, asyncKey) {
    const isFull = lock.holders.size >= lock.places && !hasPlace(lock, currentTask);
    if (isFull && !stopsNow(currentTask)) return { tag: "None" };
    return { tag: "Some", _0: yield* asyncLocked(lock, body, handlers, asyncKey) };
  }

  Object.assign(system, {
    Async: {
      sleep: waiting(function* (micros) {
        yield new Wait(micros, REAL);
      }),
      [schedulerOf]: REAL,
    },
  });
  Object.assign(exported, {
    async_scope: asyncScope,
    async_spawn: asyncSpawn,
    async_wait: asyncWait,
    async_cancel: asyncCancel,
    async_check: asyncCheck,
    async_timeout: asyncTimeout,
    async_lock: asyncLock,
    async_locked: asyncLocked,
    async_locked_now: asyncLockedNow,
    async_chance: asyncChance,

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
      const step = (input, isThrow = false) => {
        if (hasPanicked) return;
        isRunning = true;
        let outcome;
        let handoff;
        try {
          const next = isThrow ? running.throw(input) : running.next(input);
          if (next.done) code = exitCodeOf(next.value);
          if (!next.done) {
            if (next.value instanceof Wait) {
              cancelWait = sleepCancelable(next.value.micros, () => step());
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
      sleep: waiting(function* (micros) {
        yield new Wait(micros, scheduler);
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

  const SIM_DEADLOCK = "`async.simulated` is stuck: every task waits, and nothing can wake one";

  const asyncSimulate = (body, handlers, asyncKey) => {
    const scheduler = startSimulation(body, handlers, asyncKey);
    const prevHasPanicked = hasPanicked;
    while (!scheduler.done) {
      const next = popFront(scheduler.ready);
      if (next !== undefined) {
        const forwarded = stepTask(scheduler, next);
        if (forwarded !== null) {
          panic("code inside `async.simulated` cannot wait for a task or a handler outside of it");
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
        if (stopsNow(outer)) yield CANCEL_CHECK;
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
      } else if (channel.closed && channel.count === 0) {
        channel.whenOver();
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
    if (channel.count === 0) channel.whenOver();
    const receivers = [...channel.receivers.keys()];
    channel.receivers.clear();
    for (const receiver of receivers) wakeWith(channel, receiver, { tag: "None" });
    const senders = [...channel.senders.keys()];
    channel.senders.clear();
    for (const sender of senders) wakeWith(channel, sender, false);
  };

  const asyncChannel = (scope, capacity) => {
    if (capacity < 1) panic("the capacity of a channel has to be at least 1");
    if (scope.closed) panic("this scope has already ended: use it only while the function that got it runs");
    const { scheduler } = scope;
    scheduler.channels = (scheduler.channels ?? 0) + 1;
    const finish = () => dropChannel(channel);
    const channel = {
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
      // What runs when it is closed and empty: a scope can go on for long, and forgets it.
      whenOver: () => scope.finishers.delete(finish),
      scope,
    };
    scope.finishers ??= new Set();
    scope.finishers.add(finish);
    return channel;
  };

  // Closes the channel and drops the values in it, as the end of its scope does.
  const dropChannel = (channel) => {
    closeChannel(channel);
    channel.dropped = true;
    channel.values = makeQueue();
    channel.count = 0;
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

  // A channel for the answer to what goes into `channel` (EFF-56). It is in the scope of `channel`, so
  // nobody waits for the answer after that scope. If the scope has ended, it is `channel` itself, which
  // is closed and empty.
  const asyncAnswer = (channel) => (channel.scope.closed ? channel : asyncChannel(channel.scope, 1));

  // A publisher keeps the channels of its subscribers in the order in which they came. A channel
  // leaves the publisher and the scope as soon as it is closed, by its subscriber, by `publish`, or by
  // the end of the scope, also if there are values in it that nobody receives any more. The scope does
  // not know the publisher itself, which would stay in there.
  const asyncPublisher = (scope) => {
    if (scope.closed) panic("this scope has already ended: use it only while the function that got it runs");
    return { scope, subscribers: new Set() };
  };

  const asyncSubscribe = (publisher, capacity) => {
    const channel = asyncChannel(publisher.scope, capacity);
    channel.whenClosed = () => {
      publisher.subscribers.delete(channel);
      channel.whenOver();
    };
    publisher.subscribers.add(channel);
    return channel;
  };

  // A subscriber without room is closed, so it learns that it missed a value.
  const asyncPublish = (publisher, value) => {
    for (const channel of [...publisher.subscribers]) {
      if (!trySend(channel, value)) closeChannel(channel);
    }
  };

  const asyncElapsed = () => BigInt(currentTask?.scheduler.now ?? 0);

  const asyncSubscribers = (publisher) => publisher.subscribers.size;

  Object.assign(exported, {
    async_try_send: trySend,
    async_answer: asyncAnswer,
    async_publisher: asyncPublisher,
    async_subscribe: asyncSubscribe,
    async_publish: asyncPublish,
    async_subscribers: asyncSubscribers,
    async_elapsed: asyncElapsed,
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

  // Notes what a test does now, for the message if it does not end (MOD-22).
  let noteTest = () => {};
  // The lines below the result of the test that runs.
  let remarks = [];

  Object.assign(exported, {
    catch_panic: catchPanic,
    test_note: (text) => noteTest(text),
    test_remark: (text) => void remarks.push(`\n  ${text}`),
    // `asterion test --seed` gives the seed in this variable (MOD-25).
    test_seed: () => BigInt(globalThis.process?.env?.ASTERION_TEST_SEED ?? 0),
    catch_panic_waiting: catchPanicWaiting,
  });

  // part: foreign needs: core, numbers
  // Foreign code that catches a panic does not let the program go on.
  const back = () => {
    if (hasPanicked) panic("foreign code caught a panic and continued, which it must not do");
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
        panic(`the foreign function \`${border.name}\` waits for a promise, which \`async.simulated\` cannot do`);
      }
      const promise = callForeign(border, { parameters: border.parameters, result: shapes.any }, run, values, handlers);
      const value = yield new PromiseWait(Promise.resolve(promise), undefined, border.name);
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
    if (passing.escaped !== undefined) panic("foreign code caught a failure of the program and continued, which it must not do");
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
            panic(`\`${key}\` has no handler any more: foreign code called this function after \`${passing.name}\` had returned`);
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
  // Reading a line stops everything until one comes. So what was written before has to be out by then:
  // Node would keep it while the pipe is full, and write it only after the program.
  globalThis.process?.stdout?._handle?.setBlocking?.(true);
  // The standard input, which only Node has. The bytes of `buffer` from `start` to `end` were read, and not
  // used yet. The first `searched` of them have no line end.
  const inputBytes = { buffer: new Uint8Array(0), start: 0, end: 0, searched: 0, isDone: false };
  const unread = () => inputBytes.end - inputBytes.start;
  const addInput = (part) => {
    const length = unread();
    if (inputBytes.end + part.length > inputBytes.buffer.length) {
      // Twice the room that is needed, so that a long line is not copied with each part of it.
      const all = new Uint8Array(2 * (length + part.length));
      all.set(inputBytes.buffer.subarray(inputBytes.start, inputBytes.end));
      Object.assign(inputBytes, { buffer: all, start: 0, end: length });
    }
    inputBytes.buffer.set(part, inputBytes.end);
    inputBytes.end += part.length;
  };
  // The first bytes, at most `count` of them, which are valid until more is read.
  const takeInput = (count) => {
    const from = inputBytes.start;
    inputBytes.start += Math.min(count, unread());
    inputBytes.searched = 0;
    return inputBytes.buffer.subarray(from, inputBytes.start);
  };
  // How many bytes come before the next line end, or -1 if none is there yet.
  const lineLength = () => {
    const { buffer, start, end, searched } = inputBytes;
    const at = buffer.subarray(start, end).indexOf(10, searched);
    if (at < 0) inputBytes.searched = end - start;
    return at;
  };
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
    addInput(part.subarray(0, count));
  };
  // Takes the line that has `length` bytes before its end, or what is left for -1, as text. What is not
  // UTF-8 becomes U+FFFD.
  const takeLine = (length) => {
    if (length < 0 && unread() === 0) return { tag: "None" };
    const bytes = takeInput(length < 0 ? unread() : length + 1);
    const line = new TextDecoder("utf-8", { ignoreBOM: true }).decode(length < 0 ? bytes : bytes.subarray(0, length));
    return { tag: "Some", _0: line.endsWith("\r") && length >= 0 ? line.slice(0, -1) : line };
  };
  const readLine = () => {
    let length = lineLength();
    while (length < 0 && !inputBytes.isDone) {
      readMore();
      length = lineLength();
    }
    return takeLine(length);
  };
  const readBytes = (count) => {
    while (count > 0 && unread() === 0 && !inputBytes.isDone) readMore();
    return Array.from(takeInput(count));
  };
  // Only a program of the native target can hide what is typed.
  const refuseSecret = () => {
    if (globalThis.process?.stdin?.isTTY === true)
      panic("a program for the browser cannot hide what is typed: build it as a native program");
  };
  // Bytes for the output. Bytes of a character can come one after the other.
  const outputText = new TextDecoder("utf-8", { ignoreBOM: true });
  const writeBytes = (bytes) => {
    if (globalThis.process?.stdout === undefined)
      print(outputText.decode(Uint8Array.from(bytes), { stream: true }));
    else process.stdout.write(Uint8Array.from(bytes));
  };
  const terminal = (part) => {
    const names = { Input: "stdin", Output: "stdout", Errors: "stderr" };
    const stream = globalThis.process?.[names[part.tag]];
    if (stream?.isTTY !== true) return { tag: "None" };
    const { NO_COLOR, TERM } = process.env;
    const has_colors = !NO_COLOR && TERM !== "dumb";
    return { tag: "Some", _0: { columns: stream.columns ?? 80, has_colors } };
  };
  const consoleOperations = {
    write: print,
    write_bytes: writeBytes,
    write_error: (text) => writeTo(errorOutput, text),
    terminal,
  };
  Object.assign(system, {
    Console: {
      ...consoleOperations,
      read_line: readLine,
      read_bytes: readBytes,
      read_secret: () => {
        refuseSecret();
        return readLine();
      },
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
      addInput(chunk);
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
  const readLineWaiting = waiting(function* () {
    while (true) {
      const length = lineLength();
      if (length >= 0) return takeLine(length);
      if (inputFailure !== undefined) throw inputFailure;
      if (inputBytes.isDone) return takeLine(-1);
      startInput();
      if (inputBytes.isDone || inputFailure !== undefined) continue;
      yield new PromiseWait(waitInput());
    }
  });
  const readBytesWaiting = waiting(function* (count) {
    startInput();
    while (count > 0 && unread() === 0 && !inputBytes.isDone) {
      if (inputFailure !== undefined) throw inputFailure;
      yield new PromiseWait(waitInput());
    }
    return Array.from(takeInput(count));
  });
  const systemConsoleWaiting = {
    ...consoleOperations,
    read_line: readLineWaiting,
    read_bytes: readBytesWaiting,
    read_secret: waiting(function* () {
      refuseSecret();
      return yield* readLineWaiting();
    }),
  };

  Object.assign(systemWaiting, {
    Console: systemConsoleWaiting,
  });
  systemConsoleWaiting[blocking] = system.Console;
  closers.push(stopInput);

  // part: http needs: core
  // The web client, which uses the `fetch` of the platform. A stream is a request whose answer is
  // read in parts. An open stream has a number, like a file.
  const openStreams = new Map();
  let lastStream = 0;
  const httpError = ({ url, repeatable }, problem) => ({ tag: "Err", _0: { url, problem, repeatable } });
  // Whether sending a request again does no more than sending it once: its method says so, or it has a
  // key by which the server knows it again.
  const isRepeatable = ({ method, headers }) =>
    !["Post", "Patch"].includes(method.tag) ||
    headers.some((header) => header.name.toLowerCase() === "idempotency-key");
  const systemMessage = (error) => {
    const cause = error?.cause;
    if (typeof cause?.message === "string" && cause.message !== "") return cause.message;
    if (typeof error?.message === "string" && error.message !== "") return error.message;
    return "the request failed";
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
        return { tag: "NotConnected", _0: "nothing is listening there, so the connection was refused" };
      case "EAI_AGAIN":
        return { tag: "NotConnected", _0: "its address was not found, because no name server answered" };
      case "ENOTFOUND":
      case "EAI_NONAME":
      case "EAI_NODATA":
        return { tag: "NotConnected", _0: "there is no server with this name" };
      case "ETIMEDOUT":
      case "UND_ERR_CONNECT_TIMEOUT":
      case "UND_ERR_HEADERS_TIMEOUT":
      case "UND_ERR_BODY_TIMEOUT":
        return { tag: "TimedOut" };
      case "ECONNRESET":
        if (message.includes("before secure TLS connection")) {
          return { tag: "NotConnected", _0: "it closed the connection before it was encrypted" };
        }
        return { tag: "ConnectionLost", _0: "the other side closed it" };
      case "EPIPE":
      case "UND_ERR_SOCKET":
      case "UND_ERR_CLOSED":
        return { tag: "ConnectionLost", _0: "the other side closed it" };
      default:
        return { tag: "Other", _0: `no answer came (${message})` };
    }
  };
  // A URL with `http` or `https`. In a browser, one without a scheme is relative to the page, as
  // for `fetch`; elsewhere there is no page, so it cannot be read. As in a program, a host of another
  // alphabet is written as `xn--...`, and a password does not belong into a URL.
  const httpUrl = (text) => {
    const page = globalThis.location?.href;
    const host = /^[a-z][a-z0-9+.-]*:[\\/]*([^\\/?#]*)/i.exec(text)?.[1] ?? "";
    if (/[^\0-\x7f]|@/.test(host)) return null;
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
    stream.limit.end();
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
  // `fetch` takes and gives the bytes of the value of a header as one character each, and they are UTF-8,
  // as on the native target.
  const isPlain = (text) => /^[\x00-\x7f]*$/.test(text);
  const headerToBytes = (text) =>
    isPlain(text)
      ? text
      : Array.from(new globalThis.TextEncoder().encode(text), (byte) => String.fromCharCode(byte)).join("");
  const headerFromBytes = (bytes) =>
    isPlain(bytes)
      ? bytes
      : new globalThis.TextDecoder("utf-8", { ignoreBOM: true }).decode(
          Uint8Array.from(bytes, (byte) => byte.charCodeAt(0)),
        );
  // Whether `fetch` can send these headers. Its message about one that it cannot send has the value
  // of the header, which can be a secret.
  const canSend = (headers) => {
    try {
      return new globalThis.Headers(headers) !== null;
    } catch {
      return false;
    }
  };
  // The headers that go on to another origin, as in `redirects.rs` of the native target.
  const forEverybody = new Set(
    (
      "accept accept-charset accept-encoding accept-language cache-control content-encoding " +
      "content-language content-location content-type if-match if-modified-since if-none-match " +
      "if-range if-unmodified-since range user-agent"
    ).split(" "),
  );
  // Those that `fetch` leaves out there on its own.
  const leftOut = new Set(["authorization", "cookie", "host", "proxy-authorization"]);
  const isOwn = ([name]) => {
    const lower = name.toLowerCase();
    return !forEverybody.has(lower) && !leftOut.has(lower);
  };
  // `fetch` that follows an answer to another address, and notes in `about` that it did. It gives headers
  // such as `x-api-key` to every address, so with one of them each step is a request of its own. So it is
  // for a request that must not be sent twice, to know at which step it failed. In a browser that would
  // not work, because a page there does not see where an answer points to.
  const fetchOn = async (target, options, about) => {
    const isPage = globalThis.location !== undefined;
    const isStepwise = options.headers.some(isOwn) || (!about.repeatable && !isPage);
    if (options.redirect !== "follow" || !isStepwise) {
      const response = await globalThis.fetch(target, options);
      about.isElsewhere = response.redirected;
      return response;
    }
    let url = new globalThis.URL(target);
    let next = { ...options, redirect: "manual" };
    for (let count = 0; count <= 20; count += 1) {
      about.isElsewhere = count > 0;
      const response = await globalThis.fetch(url.href, next);
      const place = response.headers.get("location");
      if (![301, 302, 303, 307, 308].includes(response.status) || place === null) return response;
      // One character for each byte, as in `readable` of `redirects.rs`.
      const readable = place.replace(/[\x80-\xff]/g, (byte) => `%${byte.charCodeAt(0).toString(16).toUpperCase()}`);
      const to = new globalThis.URL(readable, url);
      if (to.protocol !== "http:" && to.protocol !== "https:") {
        throw new TypeError("URL scheme must be a HTTP(S) scheme");
      }
      let { body, headers, method } = next;
      const isRead = method === "GET" || method === "HEAD";
      if (response.status === 303 ? !isRead : response.status < 303 && method === "POST") {
        method = "GET";
        body = undefined;
        headers = headers.filter(([name]) => !/^content-/i.test(name));
      }
      if (to.origin !== url.origin) {
        headers = headers.filter(([name]) => forEverybody.has(name.toLowerCase()));
      }
      await response.body?.cancel();
      url = to;
      next = { ...next, body, headers, method };
    }
    throw new TypeError("redirect count exceeded");
  };
  // The same as `after_answer` in `redirects.rs`: a server that pointed elsewhere may have done what was
  // asked, so for a request that must not be sent twice, what comes after never says the opposite.
  const isAfterAnswer = (about) => about.isElsewhere && !about.repeatable;
  const elsewhere = (what) => ({
    tag: "Other",
    _0: `the server redirected to another address, and that did not answer (${what})`,
  });
  // Ends a request that takes longer than its time: until the body was read if the program wants all of it, and
  // otherwise until the next thing comes. `signal` says that the time ran out, and not that somebody stopped it.
  const limited = (controller, { within, is_whole: isWhole }) => {
    const millis = Number(within);
    const limit = { controller, millis, isWhole, isOver: false, timer: null };
    limit.start = () => {
      if (millis === 0 || (isWhole && limit.timer !== null)) return;
      clearTimeout(limit.timer);
      limit.timer = setTimeout(() => {
        limit.isOver = true;
        controller.abort();
      }, Math.min(millis, 2147483647));
    };
    limit.pause = () => {
      if (!isWhole) limit.end();
    };
    limit.end = () => {
      clearTimeout(limit.timer);
      limit.timer = null;
    };
    return limit;
  };
  const timedOut = { tag: "TimedOut" };
  // Sends a request with `fetch`.
  const openStream = waiting(function* (request) {
    const url = request.url;
    const about = { url, repeatable: isRepeatable(request), isElsewhere: false };
    const target = httpUrl(url);
    if (target === null) return httpError(about, { tag: "BadUrl" });
    if (typeof globalThis.fetch !== "function") {
      return httpError(about, {
        tag: "Other",
        _0: "this platform has no `fetch`",
      });
    }
    const { certificate, roots, proxy } = request;
    if ([certificate, roots, proxy].some((one) => one.tag === "Some")) {
      const message = "only a program on the native target has certificates and a proxy of its own";
      return httpError(about, { tag: "Other", _0: message });
    }
    const controller = new globalThis.AbortController();
    const method = request.method.tag.toUpperCase();
    const headers = request.headers.map(({ name, value }) => [name, headerToBytes(value)]);
    const has = (name) => request.headers.some((header) => header.name.toLowerCase() === name);
    if (!has("accept-encoding")) headers.push(["accept-encoding", "gzip, deflate, br, zstd"]);
    if (!has("user-agent")) headers.push(["user-agent", "asterion"]);
    if (!canSend(headers)) {
      return httpError(about, {
        tag: "Other",
        _0: "the request has a header that cannot be sent",
      });
    }
    const options = {
      method,
      headers,
      redirect: request.follows_redirects ? "follow" : "manual",
      signal: controller.signal,
    };
    if (request.body.length > 0 && method !== "GET" && method !== "HEAD") {
      options.body = Uint8Array.from(request.body);
    }
    const limit = limited(controller, request);
    limit.start();
    let response;
    try {
      response = yield new PromiseWait(fetchOn(target, options, about), () => {
        limit.end();
        controller.abort();
      });
      limit.pause();
    } catch (error) {
      limit.end();
      if (limit.isOver) return httpError(about, timedOut);
      const problem = httpProblem(error);
      const isUnsent = problem.tag === "NotConnected";
      return httpError(about, isUnsent && isAfterAnswer(about) ? elsewhere(problem._0) : problem);
    }
    if (isAfterAnswer(about) && [408, 425, 429].includes(response.status)) {
      limit.end();
      controller.abort();
      return httpError(about, elsewhere(`status ${response.status}`));
    }
    return answerStream(response, controller, about, limit);
  });
  // Whether `fetch` decodes the body. Its headers are then about a body that nobody has any more.
  const isDecoded = (response) => {
    const named = (response.headers.get("content-encoding") ?? "").toLowerCase().split(",");
    const codings = named.map((coding) => coding.trim()).filter((coding) => coding !== "");
    return codings.length > 0 && codings.every((coding) => decodedByFetch.has(coding));
  };
  const decodedByFetch = new Set(["gzip", "x-gzip", "deflate", "br", "zstd"]);
  // Keeps the answer of `fetch` as an open stream of the current task, whose body is read later.
  const answerStream = (response, controller, about, limit) => {
    // An answer that points to another address, which a browser does not let a page see.
    if (response.type === "opaqueredirect") {
      limit.end();
      const message = "it redirects to another address";
      return httpError(about, { tag: "Other", _0: message });
    }
    lastStream = newNumber(lastStream, openStreams);
    const number = lastStream;
    const headers = [];
    const body = response.body;
    const isAsItCame = body === null || !isDecoded(response);
    response.headers.forEach((value, name) => {
      if (isAsItCame || (name !== "content-encoding" && name !== "content-length")) {
        headers.push({ name, value: headerFromBytes(value) });
      }
    });
    const owner = currentTask;
    const state = {
      number,
      owner,
      closed: false,
      controller,
      limit,
      reader: body === null ? null : body.getReader(),
      status: response.status,
      headers,
      about,
      buffered: new Uint8Array(0),
      ended: body === null,
    };
    if (owner !== null) {
      if (owner.streams === null) owner.streams = new Set();
      owner.streams.add(state);
    }
    openStreams.set(number, state);
    return ok({ number, status: response.status, headers, address: "", held: { number } });
  };
  const readStream = waiting(function* (stream, count) {
    const state = openStreams.get(stream.number);
    if (state === undefined || state.closed) panic("this body was already read or closed: it can be read only once, so keep it in an array if you need it twice");
    if (count === 0) return ok([]);
    if (state.buffered.length > 0) return takeBuffered(state, count);
    if (state.ended) return ok([]);
    while (true) {
      let step;
      state.limit.start();
      try {
        step = yield new PromiseWait(state.reader.read(), () => state.controller.abort());
        state.limit.pause();
      } catch (error) {
        state.ended = true;
        state.limit.end();
        return httpError(state.about, state.limit.isOver ? timedOut : httpProblem(error));
      }
      if (step.done) {
        state.ended = true;
        state.limit.end();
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
    if (state === undefined) panic("this body was already read or closed: it can be read only once, so keep it in an array if you need it twice");
    openStreams.delete(stream.number);
    stopStream(state);
  };
  // `fetch` of a browser has no way to send a body in parts that every browser knows.
  const notInParts = ({ url }) =>
    httpError({ url, repeatable: false }, {
      tag: "Other",
      _0: "only a program on the native target can send a body in parts",
    });
  const noUpload = () => panic("there is no body that is sent in parts");
  Object.assign(system, {
    Http: {
      ask: openStream,
      begin_call: notInParts,
      upload: noUpload,
      reply: noUpload,
      drop_call: noUpload,
      download: readStream,
      drop_answer: closeStream,
    },
  });
  closers.push(abortAllStreams);
  taskClosers.push(abortTaskStreams);

  // part: answering needs: core
  // Nothing answers requests in a page, so no task has one. A test of a service without a server asks.
  Object.assign(exported, {
    http_panic: () => ({ tag: "None" }),
    http_asked: () => ({ tag: "None" }),
    http_answering: () => ({ tag: "None" }),
  });

  // part: page needs: core
  // The window of a browser with a page of `std/web/page`. Elements look like a value of the type `Html`
  // of its module `inner/tree`, and events like one of `Event` of `inner/effects`.

  // What happened and `nextHappenings` has not given yet.
  let inbox = [];
  // Resolves the promise of `nextHappenings`, while the program waits for something.
  let wakePage = null;

  const post = (event) => {
    inbox.push(event);
    if (wakePage !== null) {
      const resolve = wakePage;
      wakePage = null;
      resolve(takeInbox());
    }
  };

  const takeInbox = () => {
    const events = inbox;
    inbox = [];
    return events;
  };

  // What is there, or what comes next.
  const nextHappenings = waiting(function* () {
    if (inbox.length > 0) return takeInbox();
    return yield new PromiseWait(new Promise((resolve) => {
      wakePage = resolve;
    }));
  });

  // Unlike a timer, a message comes at once, but after everything that is ready to run.
  let soonPort = null;
  const soon = [];
  const postSoon = (event) => {
    if (soonPort === null) {
      const channel = new MessageChannel();
      channel.port1.onmessage = () => post(soon.shift());
      soonPort = channel.port2;
    }
    soon.push(event);
    soonPort.postMessage(null);
  };

  const container = () => document.getElementById("app");

  // Each node of the page has the element that it shows (`asterionHtml`), and an element the nodes of
  // its children (`asterionNodes`). Other scripts may have put nodes of their own between them.
  const attributesOf = (node) => node.asterionHtml?.attributes ?? [];
  const attributeOf = (node, tag) => attributesOf(node).find((attribute) => attribute.tag === tag);

  const isField = (node) => ["INPUT", "TEXTAREA", "SELECT"].includes(node.nodeName);

  // What a field shows is a property of it. Its attributes only say what it began with.
  const isShown = (node, attribute) =>
    isField(node) && (attribute.name === "value" || attribute.name === "checked");

  // SVG finds `xlink:href` only with the name of its space, which a browser adds where it reads HTML.
  const setAttribute = (node, name, value) => {
    if (name.startsWith("xlink:")) node.setAttributeNS("http://www.w3.org/1999/xlink", name, value);
    else node.setAttribute(name, value);
  };

  const slowlySetAttributes = (node, old, wanted) => {
    const before = new Map();
    for (const { tag, name, value } of old) if (tag === "Property") before.set(name, value);
    for (const attribute of wanted) {
      if (attribute.tag !== "Property" || isShown(node, attribute)) continue;
      const { name, value } = attribute;
      if (before.get(name) !== value) setAttribute(node, name, value);
      before.delete(name);
    }
    for (const name of before.keys()) if (!isShown(node, { name })) node.removeAttribute(name);
  };

  const setAttributes = (node, old, wanted) => {
    if (old.length !== wanted.length) return slowlySetAttributes(node, old, wanted);
    for (let index = 0; index < wanted.length; index += 1) {
      const attribute = wanted[index];
      const before = old[index];
      if (before.tag !== attribute.tag || before.name !== attribute.name) {
        return slowlySetAttributes(node, old, wanted);
      }
      if (attribute.tag === "Property" && attribute.value !== before.value && !isShown(node, attribute)) {
        setAttribute(node, attribute.name, attribute.value);
      }
    }
  };

  // Whether a person used a field of the server before the script ran. What the server wrote says what the
  // field began with, so this is asked before anything of it changes.
  const isUsed = (node) => {
    if (node.nodeName === "SELECT") {
      const first = Math.max(0, [...node.options].findIndex((option) => option.defaultSelected));
      return node.options.length > 0 && node.selectedIndex !== first;
    }
    if (node.type === "file") return node.files.length > 0;
    if (node.type === "checkbox" || node.type === "radio") return node.checked !== node.defaultChecked;
    return node.value !== node.defaultValue;
  };

  // The field in which an input method, as for Japanese, puts a word together. Writing into it would end that
  // in the middle of the word, so the field gets its text afterwards.
  let composing = null;

  // Makes a field show what the page says. What people typed, ticked, or chose in a field of the
  // server before the script ran (`wasUsed`) is kept, and the page hears it as if it had happened now.
  const setShown = (node, html, wasUsed) => {
    if (node.type === "file") {
      if (wasUsed) hearChange({ target: node });
      return;
    }
    const property = (name) =>
      html.attributes.find((attribute) => attribute.tag === "Property" && attribute.name === name);
    if (node.type === "checkbox" || node.type === "radio") {
      const checked = property("checked") !== undefined;
      if (node.checked === checked) return;
      const heard = attributeOf(node, "OnCheck");
      if (wasUsed && heard) post(heard._0(node.checked));
      else node.checked = checked;
      return;
    }
    const value = property("value")?.value;
    if (node.value === value || node === composing) return;
    const heard = attributeOf(node, "OnInput");
    if (wasUsed && heard) post(heard._0(node.value));
    else if (value !== undefined) setText(node, value);
  };

  // Another text moves the cursor to the end. If a person types into the field and the page writes it
  // in another way, as in capital letters, the cursor stays before what it was before.
  const setText = (node, value) => {
    // A field has some texts in another form, such as one with line ends of Windows. It has this one already
    // if nobody changed it since, and writing it again would only take the selection away.
    const known = node.asterionText;
    if (known?.wanted === value && known.shown === node.value && known.type === node.type) return;
    const isOpen = node === document.activeElement && isTyped(node) && node.selectionEnd !== null;
    const after = isOpen ? node.value.length - node.selectionEnd : 0;
    node.value = value;
    node.asterionText = { wanted: value, shown: node.value, type: node.type };
    if (after > 0) {
      const cursor = Math.max(0, node.value.length - after);
      node.setSelectionRange(cursor, cursor);
    }
  };

  const nameOf = (html) => (html.tag === "Text" ? "#text" : html.name);
  const keyOf = (html) => (html.tag === "Text" || html.key.tag === "None" ? null : html.key._0);
  const isSame = (one, other) => nameOf(one) === nameOf(other) && keyOf(one) === keyOf(other);

  const spaces = { svg: "http://www.w3.org/2000/svg", math: "http://www.w3.org/1998/Math/MathML" };

  // A picture of lines and a formula have elements of their own kind.
  const newNode = (html, parent) => {
    if (html.tag === "Text") return document.createTextNode("");
    const around = parent.nodeName === "foreignObject" ? null : parent.namespaceURI;
    const space = spaces[html.name] ?? (Object.values(spaces).includes(around) ? around : null);
    return space === null ? document.createElement(html.name) : document.createElementNS(space, html.name);
  };

  // An element as the server wrote it.
  const readNode = (node) => ({
    tag: "Element",
    name: node.localName,
    key: { tag: "None" },
    attributes: [...node.attributes].map(({ name, value }) => ({ tag: "Property", name, value })),
  });

  // Syncs custom `OnEvent` listeners on `node` without adding duplicate DOM listeners.
  const syncCustomEvents = (node, attributes) => {
    const wanted = new Map();
    for (const attr of attributes) {
      if (attr.tag === "OnEvent") wanted.set(attr.name, attr.run);
    }
    const active = node.asterionCustomEvents;
    if (active === undefined && wanted.size === 0) return;
    const map = active ?? (node.asterionCustomEvents = new Map());
    for (const [name, entry] of map) {
      if (!wanted.has(name)) {
        node.removeEventListener(name, entry.listener);
        map.delete(name);
      }
    }
    for (const [name, run] of wanted) {
      const existing = map.get(name);
      if (existing !== undefined) {
        existing.run = run;
      } else {
        const entry = {
          run,
          listener: (event) => {
            const detail = event.detail === undefined || event.detail === null ? "" : String(event.detail);
            post(entry.run(detail));
          },
        };
        node.addEventListener(name, entry.listener);
        map.set(name, entry);
      }
    }
  };

  // Makes `node` show `html`. `adopting` is true for a node that the server wrote.
  const show = (node, html, adopting) => {
    const old = node.asterionHtml;
    node.asterionHtml = html;
    if (html.tag === "Text") {
      if (node.data !== html._0) node.data = html._0;
      return;
    }
    const wasUsed = adopting && isField(node) && isUsed(node);
    setAttributes(node, old?.attributes ?? (adopting ? readNode(node).attributes : []), html.attributes);
    syncCustomEvents(node, html.attributes);
    if (attributeOf(node, "KeepInside") === undefined) {
      showChildren(node, html.children, adopting);
    }
    if (isField(node)) setShown(node, html, wasUsed);
  };

  // Puts `node` before `next`. Moving an element takes the focus from what is inside of it, unless the
  // browser can move it whole, so the focus and the selected part of a field are given back.
  const putBefore = (parent, node, next) => {
    if (node.parentNode === parent && parent.isConnected && parent.moveBefore !== undefined) {
      parent.moveBefore(node, next);
      return;
    }
    const active = document.activeElement;
    const isInside = active !== null && node.contains(active);
    const selection = isInside && isTyped(active) ? [active.selectionStart, active.selectionEnd] : null;
    parent.insertBefore(node, next);
    if (isInside && document.activeElement !== active) {
      active.focus({ preventScroll: true });
      // A field for something like a number has no cursor that can be moved.
      if (selection !== null && selection[0] !== null) active.setSelectionRange(...selection);
    }
  };

  const remove = (node) => {
    // A dialog that closes gives the focus back to where it was.
    for (const dialog of [node, ...(node.querySelectorAll?.("dialog") ?? [])]) {
      if (dialog.nodeName === "DIALOG" && dialog.open) dialog.close();
    }
    node.remove();
  };

  // The positions of the longest part of `order` that only grows: these nodes stay where they are.
  const staying = (order) => {
    const ends = [];
    const before = new Array(order.length);
    order.forEach((value, index) => {
      if (value < 0) return;
      let [low, high] = [0, ends.length];
      while (low < high) {
        const middle = (low + high) >> 1;
        if (order[ends[middle]] < value) low = middle + 1;
        else high = middle;
      }
      before[index] = low > 0 ? ends[low - 1] : -1;
      ends[low] = index;
    });
    const found = new Set();
    for (let index = ends.at(-1) ?? -1; index >= 0; index = before[index]) found.add(index);
    return found;
  };

  // The names by which nodes that changed their place are found again: the key, or for one without a
  // key, which one of its kind it is.
  const namesIn = (all) => {
    const counts = new Map();
    return all.map((html) => {
      const key = keyOf(html);
      if (key !== null) return `${html.name} ${key}`;
      const name = nameOf(html);
      const count = (counts.get(name) ?? 0) + 1;
      counts.set(name, count);
      return ` ${name} ${count}`;
    });
  };

  // Makes the children of `parent` look like `wanted`. A child with a key keeps its node wherever it
  // moves, so a field keeps the focus and what people typed into it.
  const showChildren = (parent, wanted, adopting) => {
    if (adopting) return adoptChildren(parent, wanted);
    const old = parent.asterionNodes ?? [];
    const nodes = new Array(wanted.length);
    let start = 0;
    while (start < wanted.length && start < old.length && isSame(old[start].asterionHtml, wanted[start])) {
      nodes[start] = old[start];
      start += 1;
    }
    let [oldEnd, end] = [old.length, wanted.length];
    while (oldEnd > start && end > start && isSame(old[oldEnd - 1].asterionHtml, wanted[end - 1])) {
      oldEnd -= 1;
      end -= 1;
      nodes[end] = old[oldEnd];
    }
    if (oldEnd > start || end > start) {
      bringBack(parent, old);
      const left = old.slice(start, oldEnd);
      const names = namesIn(left.map((node) => node.asterionHtml));
      const known = new Map(names.map((name, index) => [name, index]));
      const order = namesIn(wanted.slice(start, end)).map((name) => {
        const found = known.get(name) ?? -1;
        known.delete(name);
        return found;
      });
      for (const index of known.values()) remove(left[index]);
      const stays = staying(order);
      let next = nodes[end] ?? afterLast(parent, old);
      for (let index = order.length - 1; index >= 0; index -= 1) {
        const html = wanted[start + index];
        const isOld = order[index] >= 0;
        const node = isOld ? left[order[index]] : newNode(html, parent);
        if (!isOld) {
          // All of it is there before it is seen.
          show(node, html, false);
          parent.insertBefore(node, next);
        } else if (!stays.has(index)) putBefore(parent, node, next);
        nodes[start + index] = node;
        next = node;
      }
    }
    parent.asterionNodes = nodes;
    nodes.forEach((node, index) => {
      const html = wanted[index];
      if (html.tag === "Text" && html._0 !== node.data && node.parentNode !== parent) bringBack(parent, nodes);
      if (node.asterionHtml !== html) show(node, html, false);
    });
  };

  // A browser that translates a page puts elements `font` in place of its texts. Where the page changes
  // something, they go and the texts come back, which the browser then translates again.
  const bringBack = (parent, nodes) => {
    if (nodes.every((node) => node.parentNode === parent)) return;
    for (const node of [...parent.childNodes]) {
      if (node.nodeName === "FONT" && node.asterionHtml === undefined) node.remove();
    }
    let next = afterLast(parent, nodes);
    for (const node of nodes.toReversed()) {
      if (node.parentNode !== parent) parent.insertBefore(node, next);
      next = node;
    }
  };

  // What stands after the last node of the page in `parent`, which another script may have put there.
  const afterLast = (parent, old) => {
    const last = old.findLast((node) => node.parentNode === parent);
    return last === undefined ? null : last.nextSibling;
  };

  // The nodes that the server wrote stay if they fit what the page draws at the same place.
  const adoptChildren = (parent, wanted) => {
    const there = [...parent.childNodes];
    parent.asterionNodes = wanted.map((html, index) => {
      const old = there[index];
      const fits = old !== undefined && (old.localName ?? old.nodeName) === nameOf(html);
      const node = fits ? old : newNode(html, parent);
      if (!fits) {
        if (old === undefined) parent.append(node);
        else old.replaceWith(node);
      }
      show(node, html, fits);
      return node;
    });
    for (const extra of there.slice(wanted.length)) extra.remove();
  };

  // Whether the page is being drawn, when elements that go away lose the focus.
  let isDrawing = false;
  let isFirst = true;
  // The title of `index.html`, for a page without one of its own.
  let ownTitle = "";
  // The field or button that is to get the focus once the page shows it.
  let wantedFocus = null;
  let warnBeforeLeave = false;

  // What has the focus, or had it last, and the elements around it, the innermost first. A button that puts a
  // field in its place is gone when the field is there.
  let focusedIn = [];
  const noteFocus = () => {
    const around = upFrom(document.activeElement);
    if (around.length > 0) focusedIn = around;
  };

  // A title as `document.title` gives it.
  const collapsed = (title) => title.replace(/[\t\n\f\r ]+/g, " ").replace(/^ | $/g, "");

  const showScreen = ({ nodes, title, orders, warn_before_leave }) => {
    warnBeforeLeave = Boolean(warn_before_leave);
    if (isFirst) {
      if (container() === null) {
        panic("`index.html` needs an element with the id `app` before the script of the page, as in `<main id=\"app\"></main>`");
      }
      ownTitle = document.querySelector("title")?.dataset.own ?? document.title;
      listen();
    }
    noteFocus();
    isDrawing = true;
    showChildren(container(), nodes, isFirst);
    for (const dialog of container().querySelectorAll("dialog:not([open])")) dialog.showModal();
    isDrawing = false;
    isFirst = false;
    const wantedTitle = title.tag === "Some" ? title._0 : ownTitle;
    // The same title written again is another one for programs that read the page aloud.
    if (document.title !== collapsed(wantedTitle)) document.title = wantedTitle;
    for (const order of orders) {
      try {
        obey[order.tag](order);
      } catch (error) {
        // An address that is none, or a browser that has enough of new addresses. The page goes on.
        console.warn(`the browser did not do what the page asked for: ${error.message}`);
      }
    }
    if (wantedFocus !== null && wantedFocus()) wantedFocus = null;
    scrollBack();
  };

  // What the page orders besides showing elements, by the variants of `Order` of `inner/session`.
  const obey = {
    Rename: ({ _0: address }) => {
      globalThis.history.replaceState(entryState(), "", address);
      shownAddress = pageAddress();
    },
    Arrive: ({ address, entry: name }) => {
      atEntry = name;
      atPlace = name;
      // As in a browser, a link to the address that is shown makes no new entry.
      const isShown = new URL(address, globalThis.location.href).href === globalThis.location.href;
      globalThis.history[isShown ? "replaceState" : "pushState"](entryState(), "", address);
      shownAddress = pageAddress();
      wantedScroll = null;
      wantedPlace = globalThis.location.hash.slice(1);
      globalThis.scrollTo(0, 0);
      tellArrival();
    },
    Return: () => {
      wantedPlace = "";
      wantedScroll = scrolled.get(atPlace) ?? [0, 0];
      tellArrival();
    },
    Leave: ({ _0: address }) => globalThis.location.assign(address),
    Store: ({ name, content }) => store(name, content),
    Focus: ({ _0: label }) => {
      wantedFocus = () => focusOn(label);
    },
    FocusField: ({ _0: place }) => {
      const field = [...container().querySelectorAll("input, textarea, select")].find(
        (node) => attributeOf(node, "FieldOf")?._0 === place,
      );
      if (field !== undefined) giveFocus(field);
    },
    Copy: ({ _0: content }) => {
      const failed = () => console.warn("the browser does not let the page use the clipboard");
      if (navigator.clipboard === undefined) failed();
      else navigator.clipboard.writeText(content).catch(failed);
    },
    Download: ({ name, bytes }) => {
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([new Uint8Array(bytes)]));
      link.download = name;
      link.click();
      globalThis.setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
    },
  };

  // The element that the last part of an address names, as a browser finds it: by the text as it is, or
  // with its percent signs decoded.
  const placeOf = (name) => {
    if (name === "") return null;
    const found = document.getElementById(name);
    if (found !== null) return found;
    try {
      return document.getElementById(decodeURIComponent(name));
    } catch {
      return null;
    }
  };

  // After another page of the app appeared, the focus is on its heading, so that people who do not see
  // it hear where they are, and the next Tab begins there. Where a browser loads a page, it does that.
  let arrival = null;
  const tellArrival = () => {
    const heading = container().querySelector("h1") ?? container();
    arrival = heading;
    if (!heading.hasAttribute("tabindex")) heading.setAttribute("tabindex", "-1");
    heading.focus({ preventScroll: true });
  };

  // The names of the entry of the history that is shown: `atEntry` is that of its page, and `atPlace`
  // another one for each link to a place on the page, which has an entry of its own in the browser.
  let atEntry = "";
  let atPlace = "";
  let shownAddress = "";
  const entryState = () => ({ asterion: atEntry, place: atPlace });

  // Where people were on the pages of the history, by `atPlace`, and where they were on the one that
  // they come back to.
  const SCROLLED = "asterion-scrolled";
  let scrolled = new Map();
  let wantedScroll = null;
  // The name of the element that the address wants to be seen, until it is there.
  let wantedPlace = "";

  // The page can be too short until its data is there.
  const scrollBack = () => {
    const target = placeOf(wantedPlace);
    if (target !== null) {
      wantedPlace = "";
      target.scrollIntoView();
    }
    if (wantedScroll === null) return;
    const [x, y] = wantedScroll;
    globalThis.scrollTo(x, y);
    if (Math.abs(globalThis.scrollY - y) < 2) wantedScroll = null;
  };

  const readScrolled = () => {
    try {
      return new Map(JSON.parse(globalThis.sessionStorage.getItem(SCROLLED) ?? "[]"));
    } catch {
      return new Map();
    }
  };

  // The path and the query of the address, and the name of the entry of the history.
  const pageAddress = () => globalThis.location.pathname + globalThis.location.search;

  const startHistory = () => {
    const known = globalThis.history.state;
    // Entries of one visit are sorted by their names in the order in which they were made.
    atEntry = known?.asterion ?? `${Date.now().toString(36)}-00000000`;
    atPlace = known?.place ?? atEntry;
    shownAddress = pageAddress();
    globalThis.history.replaceState(entryState(), "");
    globalThis.history.scrollRestoration = "manual";
    scrolled = readScrolled();
    wantedScroll = scrolled.get(atPlace) ?? null;
    // The browser went there already if a service wrote the element.
    const place = globalThis.location.hash.slice(1);
    if (wantedScroll === null && placeOf(place) === null) wantedPlace = place;
    return [shownAddress, atEntry];
  };

  const listenToHistory = () => {
    globalThis.addEventListener("scroll", () => {
      scrolled.delete(atPlace);
      scrolled.set(atPlace, [globalThis.scrollX, globalThis.scrollY]);
    }, { passive: true });
    // A person who goes on is where that person wants to be.
    for (const name of ["wheel", "touchmove", "pointerdown", "keydown"]) {
      globalThis.addEventListener(name, () => {
        wantedScroll = null;
        wantedPlace = "";
        wantedFocus = null;
      }, { passive: true, capture: true });
    }
    globalThis.addEventListener("popstate", ({ state }) => {
      if (state?.asterion === undefined) {
        // A link to a place on this page, which the browser went to.
        atPlace = `${atEntry}#${Date.now().toString(36)}`;
        globalThis.history.replaceState(entryState(), "");
        return;
      }
      const isShown = state.asterion === atEntry && pageAddress() === shownAddress;
      atEntry = state.asterion;
      atPlace = state.place;
      shownAddress = pageAddress();
      if (isShown) {
        wantedScroll = scrolled.get(atPlace) ?? [0, 0];
        scrollBack();
      } else post({ tag: "Back", address: shownAddress, entry: atEntry });
    });
    globalThis.addEventListener("pagehide", () => {
      globalThis.history.scrollRestoration = "auto";
      try {
        globalThis.sessionStorage.setItem(SCROLLED, JSON.stringify([...scrolled].slice(-50)));
      } catch {
        // Only the place on the page is lost.
      }
    });
    globalThis.addEventListener("pageshow", () => {
      globalThis.history.scrollRestoration = "manual";
    });
  };

  // The elements from `node` up to the container of the page, or none if it is outside.
  const upFrom = (node) => {
    const found = [];
    const top = container();
    for (; node !== null && node !== top; node = node.parentNode) found.push(node);
    return node === null ? [] : found;
  };

  // The name of a key, as `inner/keys` has them. Shift is a part of the name of a letter: `k` and `K`.
  const nameOfKey = (event) =>
    (event.ctrlKey ? "Control+" : "") + (event.altKey ? "Alt+" : "") +
    (event.shiftKey && [...event.key].length > 1 ? "Shift+" : "") + (event.metaKey ? "Meta+" : "") +
    event.key;

  const isTyped = (node) =>
    node.nodeName === "TEXTAREA" ||
    (node.nodeName === "INPUT" && !["checkbox", "radio", "submit", "button", "file"].includes(node.type));

  // A click with a key held or with another button opens a link in another tab, and so do some links.
  const isForPage = (event, link) =>
    event.button === 0 && !event.metaKey && !event.ctrlKey && !event.shiftKey && !event.altKey &&
    !link.hasAttribute("download") && [null, "", "_self"].includes(link.getAttribute("target"));

  // Passes a click on to the innermost element that hears one.
  const hearClick = (event) => {
    if (event.defaultPrevented) return;
    for (const node of upFrom(event.target)) {
      const heard = attributeOf(node, "OnClick");
      const isLink = node.localName === "a" && node.hasAttribute("href");
      // What an address becomes that is code. The browser would show an empty page.
      if (isLink && node.getAttribute("href") === "about:invalid") event.preventDefault();
      if (heard !== undefined) {
        if (isLink && !isForPage(event, node)) return;
        if (isLink) event.preventDefault();
        post(heard._0);
        return;
      }
      // It does something of its own, which is not the matter of the elements around it.
      if (isLink || isField(node) || ["BUTTON", "LABEL", "SUMMARY"].includes(node.nodeName)) return;
    }
  };

  // The elements that hear a key while nothing has the focus, the innermost first: all but those in an
  // item of a list, because nothing says which item is meant. An open dialog is in front of the others.
  const hearingAlways = () => {
    const below = (node) =>
      (node.asterionNodes ?? [])
        .filter((child) => keyOf(child.asterionHtml) === null)
        .flatMap((child) => [...below(child), child]);
    const top = [...container().querySelectorAll("dialog[open]")].at(-1) ?? container();
    return [...below(top), top];
  };

  const hearKey = (event) => {
    // Safari sends the Enter that ends an input method after it, and only this old number says so.
    if (event.isComposing || event.keyCode === 229) return;
    const name = nameOfKey(event);
    const { target } = event;
    if ((isTyped(target) || target.isContentEditable) && [...name].length === 1) return;
    // On the heading of a page that appeared, the focus is where no person put it.
    const isNowhere = [document.body, document.documentElement, arrival].includes(target);
    for (const node of isNowhere ? hearingAlways() : upFrom(target)) {
      const heard = attributesOf(node).find(({ tag, key }) => tag === "OnKey" && key === name);
      if (heard === undefined) continue;
      event.preventDefault();
      post(heard.event);
      return;
    }
  };

  // The files that people chose, by their number.
  const chosenFiles = [];

  const hearChange = ({ target }) => {
    const ticked = attributeOf(target, "OnCheck");
    if (ticked !== undefined) post(ticked._0(target.checked));
    const chosen = attributeOf(target, "OnFiles");
    if (chosen === undefined) return;
    post(chosen._0([...target.files].map((file) => ({
      number: chosenFiles.push(file) - 1,
      name: file.name,
      media_type: file.type,
      size: BigInt(file.size),
    }))));
  };

  const listen = () => {
    listenToHistory();
    const hear = (name, heard, options) => document.addEventListener(name, heard, options);
    hear("click", hearClick);
    hear("keydown", hearKey);
    hear("change", hearChange);
    hear("compositionstart", ({ target }) => {
      composing = target;
    });
    hear("compositionend", () => {
      composing = null;
      // Firefox tells of the new text after this, so the field shows its state once that was heard.
      postSoon({ tag: "Quiet" });
    });
    hear("input", ({ target }) => {
      const heard = attributeOf(target, "OnInput");
      if (heard !== undefined) post(heard._0(target.value));
    });
    hear("focusout", (event) => {
      // The focus comes back when a person comes back to the window.
      if (isDrawing || !document.hasFocus()) return;
      for (const node of upFrom(event.target)) {
        const left = attributeOf(node, "OnLeave");
        if (left !== undefined && !node.contains(event.relatedTarget)) post(left._0);
      }
    });
    // Only a form that says where it goes leaves the page.
    hear("submit", (event) => {
      if (upFrom(event.target).length === 0) return;
      const heard = attributeOf(event.target, "OnSubmit");
      if (heard !== undefined) post(heard._0);
      if (!event.target.hasAttribute("action")) event.preventDefault();
    });
    // A dialog goes when the page no longer draws it. These two events do not go up to the document.
    for (const name of ["cancel", "close"]) {
      hear(name, (event) => {
        const heard = attributeOf(event.target, "OnClose");
        if (heard === undefined || isDrawing) return;
        event.preventDefault();
        post(heard._0);
      }, { capture: true });
    }
    globalThis.addEventListener("storage", ({ key, newValue, storageArea }) => {
      if (storageArea !== storage()) return;
      const content = newValue === null ? { tag: "None" } : { tag: "Some", _0: newValue };
      // Without a key, all of it was taken away.
      for (const name of key === null ? [...keptNames] : [key]) post({ tag: "Kept", name, content });
      if (key === null) keptNames.clear();
      else keptNames.add(key);
    });
    globalThis.addEventListener("online", () => post({ tag: "Online", _0: true }));
    globalThis.addEventListener("offline", () => post({ tag: "Online", _0: false }));
    document.addEventListener("visibilitychange", () =>
      post({ tag: "Visible", _0: document.visibilityState === "visible" }));
    globalThis.addEventListener("beforeunload", (event) => {
      if (!warnBeforeLeave) return;
      event.preventDefault();
      event.returnValue = "";
    });
  };

  // The text of an element as the page says it, also where the browser shows a translation.
  const said = (html) => (html.tag === "Text" ? html._0 : html.children.map(said).join(""));

  // The text of a label, without what is in the fields inside of it.
  const words = (html) => {
    if (html.tag === "Text") return html._0;
    if (["select", "textarea", "button"].includes(html.name)) return "";
    return html.children.map(words).join("");
  };

  // What people call a field or a button, the best name first, as `inner/find` does it.
  const namesOf = (node) => {
    const label = node.labels?.[0]?.asterionHtml;
    const own = node.nodeName === "BUTTON" ? said(node.asterionHtml) : label && words(label);
    const given = ["aria-label", "placeholder", "name"].map((name) =>
      attributesOf(node).find((one) => one.tag === "Property" && one.name === name)?.value);
    return [own, ...given].map((name) => name?.trim() ?? "");
  };

  // Gives `node` the focus, with the cursor after its text.
  const giveFocus = (node) => {
    node.focus();
    try {
      if (isTyped(node)) node.setSelectionRange(node.value.length, node.value.length);
    } catch {
      // A field for something like a day has no cursor that can be moved.
    }
  };

  // Puts the focus on the field or the button `label` that is nearest to what has it now, or had it until
  // the page took that away. Gives whether there is one.
  const focusOn = (label) => {
    const all = [...container().querySelectorAll("input, textarea, select, button")]
      .filter((node) => node.asterionHtml !== undefined);
    const kinds = all.map((node) => namesOf(node).indexOf(label));
    const best = Math.min(...kinds.filter((kind) => kind >= 0));
    const named = all.filter((_, index) => kinds[index] === best);
    if (named.length === 0) return false;
    noteFocus();
    const around = focusedIn.find((one) => one.isConnected && named.some((node) => one.contains(node)));
    giveFocus(named.find((node) => around?.contains(node)) ?? named[0]);
    return true;
  };

  // The answers that the server wrote into the page for its first calls, as `inner/answers` writes
  // them, or null before the first call of `takeAnswer`.
  let firstAnswers = null;

  const readAnswers = () => {
    const text = document.getElementById("page-answers")?.textContent ?? "";
    try {
      return text === "" ? [] : JSON.parse(text);
    } catch {
      return [];
    }
  };

  const sameFields = (left, right) =>
    left.length === right.length &&
    left.every((field, index) => field.name === right[index].name && field.value === right[index].value);

  // The answer for `request`, which is used up then. It is found as `answers.take` finds it: by method,
  // URL, headers, and body.
  const takeAnswer = (request) => {
    firstAnswers ??= readAnswers();
    let body;
    try {
      body = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(request.body));
    } catch {
      return { tag: "None" };
    }
    const method = request.method.tag.toUpperCase();
    const position = firstAnswers.findIndex((answered) =>
      answered.method === method &&
      answered.url === request.url &&
      answered.body === body &&
      sameFields(answered.headers, request.headers));
    if (position < 0) return { tag: "None" };
    const [found] = firstAnswers.splice(position, 1);
    const headers = found.answer_headers.map(({ name, value }) => ({ name, value }));
    const bytes = Array.from(new TextEncoder().encode(found.answer));
    return { tag: "Some", _0: { status: Number(found.status), headers, body: bytes } };
  };

  const bytesOfFile = waiting(function* (number) {
    const read = chosenFiles[number].arrayBuffer().catch(() => null);
    const buffer = yield new PromiseWait(read);
    return buffer === null ? { tag: "None" } : { tag: "Some", _0: Array.from(new Uint8Array(buffer)) };
  });

  // What the browser keeps for this server, or null if a person or a setting forbids it.
  const storage = () => {
    try {
      return globalThis.localStorage;
    } catch {
      return null;
    }
  };

  // The names of the texts that the page knows of what is kept.
  const keptNames = new Set();

  const readStored = () => {
    const all = Object.entries(storage() ?? {});
    for (const [name] of all) keptNames.add(name);
    return all;
  };

  const store = (name, content) => {
    keptNames.add(name);
    try {
      if (content.tag === "None") storage()?.removeItem(name);
      else storage()?.setItem(name, content._0);
    } catch (error) {
      // The storage is full. The page still has the value.
      console.warn(`the browser did not save \`${name}\`: ${error.message}`);
    }
  };

  // Covers a page whose program has ended with a panic, because nothing on it works any more.
  showEnd = () => {
    const cover = document.createElement("div");
    cover.id = "asterion-ended";
    cover.setAttribute("role", "alertdialog");
    cover.style.cssText = "position:fixed;inset:0;z-index:2147483646;display:grid;place-content:center;" +
      "gap:1rem;text-align:center;background:Canvas;color:CanvasText;opacity:0.95;font:1.1rem system-ui";
    const text = document.createElement("p");
    text.textContent = "Something went wrong.";
    const button = document.createElement("button");
    button.textContent = "Load the page again";
    button.onclick = () => globalThis.location.reload();
    cover.append(text, button);
    // A script in the head can end before there is a body.
    (document.body ?? document.documentElement).append(cover);
    button.focus();
  };

  Object.assign(system, {
    Browser: {
      address: startHistory,
      stored: readStored,
      is_online: () => globalThis.navigator?.onLine ?? true,
      is_visible: () => (globalThis.document?.visibilityState ?? "visible") === "visible",
      show: showScreen,
      next: nextHappenings,
      post,
      post_soon: postSoon,
      answer: takeAnswer,
      bytes_of: bytesOfFile,
    },
  });

  // part: tests needs: catching, core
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

  // Says after a sixth of the time limit that a test still runs, and after all of it that the test
  // failed (MOD-22). A test that calculates for ever never lets this thread do anything else, so
  // another one looks at the time, and then ends Node, because nothing else stops the test. Gives
  // the function that says which test starts.
  const watchTests = (names) => {
    const threads = globalThis.process?.getBuiltinModule?.("node:worker_threads");
    if (threads === undefined) return () => {};
    const running = new Int32Array(new SharedArrayBuffer(4)).fill(-1);
    // What the test does now: how many bytes, and the text in UTF-8, the first 64 KiB of it.
    const length = new Int32Array(new SharedArrayBuffer(4));
    const noted = new Uint8Array(new SharedArrayBuffer(65536));
    noteTest = (text) => {
      const bytes = new TextEncoder().encode(text).subarray(0, noted.length);
      Atomics.store(length, 0, 0);
      noted.set(bytes);
      Atomics.store(length, 0, bytes.length);
    };
    const seconds = Number(process.env.ASTERION_TEST_LIMIT ?? 60);
    const watching = ({ running, length, noted, names, seconds, failed }) => {
      const { writeSync } = require("node:fs");
      while (true) {
        const test = Atomics.load(running, 0);
        const isOver = (time) => Atomics.wait(running, 0, test, time * 1000) === "timed-out";
        if (test < 0) {
          Atomics.wait(running, 0, test);
        } else if (isOver(seconds / 6)) {
          const name = names[test];
          writeSync(2, `still running: ${name} (${Math.floor(seconds / 6)}s)\n`);
          if (!isOver((seconds * 5) / 6)) continue;
          const time = `${seconds} second${seconds === 1 ? "" : "s"}`;
          const why = `it did not end within ${time}, and the tests after it did not run`;
          const text = new TextDecoder().decode(noted.slice(0, Atomics.load(length, 0)));
          writeSync(1, `${failed} ${name} (${seconds.toFixed(1)}s): ${why}${text}\n`);
          process.kill(process.pid, "SIGTERM");
        }
      }
    };
    const data = { running, length, noted, names, seconds, failed: painted("1;31", "failed") };
    const code = `(${watching})(require("node:worker_threads").workerData)`;
    new threads.Worker(code, { eval: true, execArgv: [], workerData: data }).unref();
    return (test) => {
      Atomics.store(running, 0, test);
      Atomics.notify(running, 0);
    };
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
    // Runs all tests, also after one fails. `failures` has a function for each way in which a test
    // can fail, which writes the failure as text.
    // A panic in a value outside of functions ends the run, as it ends a program (PRG-05).
    // A test is done when the timers that it started are done, and a panic in what they call
    // is a panic of the test.
    test: async (tests, values) => {
      const broken = problem(() => values());
      if (broken !== undefined) {
        console.error(`panic: ${broken.panic}`);
        setExitCode(101);
        return;
      }
      const starts = watchTests(tests.map(({ name }) => name));
      watchTimers();
      let passed = 0;
      const failing = (fail) => ([key, text]) => {
        const raise = (error) => {
          const calls = listing(placesOf(new Error()).map(callLine), false);
          return fail.raise(`it failed with ${text(error)}${calls}`);
        };
        return [key, { raise }];
      };
      for (const [test, { name, failures = {}, run }] of tests.entries()) {
        starts(test);
        remarks = [];
        const start = performance.now();
        const handlers = (fail) => Object.fromEntries(Object.entries(failures).map(failing(fail)));
        let found = problem((fail) => run(handlers(fail)));
        reportLate = (late) => {
          found ??= late;
        };
        const seconds = 5;
        if (!(await timersAreDone(seconds * 1000))) {
          found ??= { panic: `its timers did not end after ${seconds} seconds` };
        }
        const took = (performance.now() - start) / 1000;
        // The result of a slow test says how long it took (MOD-22).
        const time = took < 1 ? "" : ` (${took.toFixed(1)}s)`;
        if (found === undefined) {
          passed += 1;
          console.log(`${painted("38;5;33", "ok")} ${name}${time}${remarks.join("")}`);
        } else {
          const message = found.panic ?? found.error;
          console.log(`${painted("1;31", "failed")} ${name}${time}: ${paintedMessage(message)}`);
        }
      }
      console.log(`${passed} of ${tests.length} tests passed`);
      if (passed < tests.length) setExitCode(1);
    },
  });

  // part: end needs: core
  for (const handler of Object.values(system)) handler[lasting] = true;
  for (const handler of Object.values(systemWaiting)) handler[lasting] = true;
  return exported;
})();
