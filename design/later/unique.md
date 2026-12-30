# `unique`: Changing Values in Place

**What:** Marks a value that has only one owner, so it can be changed in place and handed over.

**Why later:** It is the most complicated part of the language, and none of the example programs needed it. The compiler can often find these cases on its own.

**Come back when:** A real program is too slow, and measurements show that copying is the reason.

## Rules
- **[MODE-08]** A `unique` value guarantees that the current binding holds the sole live reference to that value at runtime.
- **[MODE-09]** Using a `unique` binding by value consumes it, unless it is only borrowed per `[MODE-33]`; any subsequent use of the same binding in the same control-flow path is a compile-time error. Assigning a new value to a consumed `mut` binding makes it usable again.
- **[MODE-10]** A `mut` variable holding a `unique` value is changed in place by assignment (`[EXP-07]`), and `{ ..value, name: x }` reuses its memory on native targets.
- **[MODE-11]** A `unique` value MAY be silently dropped (affine semantics) if not consumed before scope exit or early return.
- **[MODE-33]** **Borrowing:** Some uses of a `unique` binding only read it. They do not consume it, and it stays `unique` afterwards:
  - Passing it to a parameter marked `local`. For the length of the call, neither the called function nor any other argument may change or consume it.
  - Reading a field or element. An ordinary field gives an ordinary value. A field whose type is `unique` is borrowed in the same way.
  ```ml
  // len takes `local Array[T]`, and sort takes `unique Array[T]`
  let n = numbers.len()         // borrows: numbers is still usable
  let sorted = numbers.sort()   // consumes numbers
  ```
- **[MODE-34]** **Borrows that last longer:** If a call returns a `local` value that may hold the borrowed value (`[MODE-06]`, as `local-containers.md` would change it), such as a `Slice`, the original SHALL NOT be changed or consumed until the block of the variable holding the result ends. Without a variable, the borrow ends with the statement. A part of the result whose declared type is just a type parameter, as in `fn first[T](items: local Array[T]) -> local Option[T]`, is an element rather than the borrowed value; it is an ordinary value unless `T` is itself `unique`.
- **[MODE-35]** **Borrowing in closures:** A closure that only borrows a captured `unique` value is `local`, not `once`, and the value SHALL NOT be consumed until the closure's block ends. Where a closure that is not `local` is required, as for `spawn`, the value moves into the closure when the closure is created.
- **[MODE-37]** **Matching:** `match` on a `unique` value follows `[MODE-33]`: testing it and binding its ordinary parts only borrows it. A pattern that binds a `unique` or `once` part takes that part out and consumes the whole value. This happens only once the arm is chosen, so a guard that fails leaves the value untouched for the next arm; the guard itself can only borrow such parts.
- **[MODE-38]** **`unique` by inference:** A local variable without a mode annotation is treated as `unique` from the moment it receives a new value, such as a literal or a `unique` result, until the value is shared. This only makes changes cheaper; it never causes an error. The compiler SHALL warn when an assignment to an element inside a loop has to copy the whole array.
- **[EXP-24]** If `base` is `unique` and consumed by the update, the native backend SHALL reuse `base`'s allocation in place per `[MODE-10]`.
