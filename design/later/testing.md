# More Ways to Test

**What:** Tests with random inputs, and skipping tests whose code has not changed.

**Why later:** `test` blocks are enough for now.

**Come back when:** There is a test runner, and a project in which tests are slow.

## Rules
- **[MOD-25]** **Property tests:** `forall` runs a test body for many generated inputs:
  ```ml
  test "reversing twice changes nothing" {
    Check.forall(fn(items: List[i32]) {
      assert(items.reverse().reverse() == items)
    })
  }
  ```
  - The input type SHALL implement `Arbitrary`, which can be derived. An opaque type implements it by hand, so that generated values pass its checks.
  - When an input fails, the runner searches for a smaller one that also fails, then reports it together with the seed that reproduces the run.
- **[MOD-27]** **Unchanged tests are skipped:** Because a test handles all its effects itself (`[MOD-23]`), it gives the same result until its code changes. `asterion test` therefore skips a test that passed before if neither the test nor anything it uses has changed, and reports how many it skipped. Code that the test uses is found through the compiler, not by file.
  - The compiler version, target, and build options count as part of the code. Tests that failed always run again, and so do tests that reach `extern` declarations outside the standard library.
  - Property tests use the same seed every time. `asterion test --all` runs every test and gives property tests a new seed.
