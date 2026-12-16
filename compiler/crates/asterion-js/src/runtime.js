// What programs need while they run. `$` cannot be a name in Asterion.
const $ = (() => {
  class Panic extends Error {}

  const panic = (message) => {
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

  // Why a test fails, or nothing if it passes.
  const problem = (run) => {
    try {
      run();
      return undefined;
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
      for (const { name, run } of tests) {
        const message = problem(run);
        if (message === undefined) passed += 1;
        console.log(message === undefined ? `ok ${name}` : `failed ${name}: ${message}`);
      }
      console.log(`${passed} of ${tests.length} tests passed`);
      if (passed < tests.length) process.exitCode = 1;
    },
  };
})();
