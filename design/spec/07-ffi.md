# 07 — Foreign Code

Only the syntax is settled. What may cross the border, and how it is checked, is in `../later/foreign-code.md`.

- **[FFI-01]** Foreign functions are declared inside target-tagged `extern` blocks:
  ```ml
  extern "c" {
    fn sqlite3_open(path: CStr, db: Ptr[Ptr[SqliteDb]]) -> i32 does IO
  }

  extern "js" from "date-fns" {
    fn format(date: JsValue, fmt: String) -> String does ()
  }
  ```
- **[FFI-02]** Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row. Leaving out the row is a compile-time error.
- **[FFI-03]** The empty row `does ()` claims that a foreign function is pure (e.g., deterministic math or formatting). The compiler trusts this claim and cannot verify it.
- **[FFI-04]** An `extern` function is called like any other function, so calling one with effects requires those effects in the caller's row.
