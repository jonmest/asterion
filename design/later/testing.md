# More Ways to Test

**What:** Skipping tests whose code has not changed.

**Why later:** The tests of every project run in seconds.

**Come back when:** There is a project in which tests are slow.

## Rules
- **[MOD-27]** **Unchanged tests are skipped:** Because a test handles all its effects itself (`[MOD-23]`), it gives the same result until its code changes. `asterion test` therefore skips a test that passed before if neither the test nor anything it uses has changed, and reports how many it skipped. Code that the test uses is found through the compiler, not by file.
  - The compiler version, target, and build options count as part of the code. Tests that failed always run again, and so do tests that reach `extern` declarations outside the standard library.
  - Property tests use the same seed every time (`[MOD-25]`). `asterion test --all` runs every test, and so does `--seed`.
