# Clearer Explanations of What the Language Already Does

**What:** Places where the guide or generated documentation leaves readers to guess at a rule, or where a rule looks like a workaround until its reason is visible. No change to the language is proposed here.

**Why later:** The rules are settled and the compiler checks them. The trouble is finding and understanding them quickly.

**Come back when:** The guide is revised for a release, or a reader of the language has to ask about one of these.

## Points to explain

- **`local` is not a borrow.** In a signature, `local String` says that the function may use the text but not keep it. A caller passes an ordinary value and never writes `local`. Say this once in the guide, near where `local` and `kept` are first shown, and keep generated signatures from making it look like a lifetime. `local` matters only for values that end at a boundary; numbers, `Bool`, `Char`, and `Unit` are copied.
- **Private, package, and public across files.** Show one small package with:
  - a declaration without a modifier, visible only in its file;
  - a `pub(pkg)` declaration, visible in other files of the package;
  - a `lib.ast` index, passing names on with `pub import module (Name, ...)`;
  - a test in the package using a `pub(pkg)` declaration.

  Say that terms in parentheses are required, that `as` is not allowed there, that a part of an index is not imported by another package, and that a `pub` declaration in a part is not reachable from outside unless the index passes it on.
- **Changes to values and effects.** Put these together in one place with short examples:
  - a place assignment such as `record.field = value` or `items[i] = value` needs the root variable to be `let mut`;
  - the meaning is a change to that variable only, and other holders keep the old value;
  - `push`, `insert`, `update`, and `remove` give a new value, so the result is assigned back;
  - native programs may change in place when nobody else can see the value, and the guide says when the compiler warns about copying in a loop;
  - a closure that changes an outside `mut` variable has an effect (`[EFF-59]`), is local to that variable's block, and cannot go where a function without effects is required.

  State that building an array or map in a `let mut` with reassignment is ordinary code, not something to avoid with `fold`.
- **What a codec writes.** Add a small table or side-by-side examples for records, tuples, sum types, options, arrays, lists, sets, maps, and numbers. Make these points explicit:
  - `Codec` is a name for `Encode + Decode`, and `std/encoding` must be imported to derive it;
  - a record becomes an object with its field names, while a tuple becomes an array of its values;
  - `null` and `Option` interact as described for JSON, and an `Option` inside an `Option` cannot be written;
  - fields can be renamed with `as`, and `names:` changes the regular form of names;
  - CSV rows are named by their header, and a non-text value inside a row is JSON in its column.

  Say when a record is the right choice over a tuple: when names and evolving fields matter. Do not say tuples cannot be encoded or decoded.
- **Texts, arrays, and numbers at their costs.** Group these quick facts in the guide where a new writer looks first:
  - there is no `text[i]`; `chars()` makes an array, `char_len()` counts characters, `byte_len()` counts UTF-8 bytes, and `take`/`skip` count characters;
  - `split` panics on an empty separator and `replace` panics on an empty part;
  - array positions are `usize`; `items[i]` panics when out of range and `items.get(i)` gives `Option`;
  - integer literals default to `i32`; different number types never mix without a conversion;
  - `to_i32()` and similar conversions panic when the value does not fit, while `try_to_i32()` gives `Option`;
  - `round(places: n)` rounds, and `to_fixed(n)` gives text.
- **Why a one-variant sum needs `|`.** Explain that `type A = B` is a transparent alias, so a one-variant sum is written `type A = | B`. Multiline formatters put `|` on every variant. Point to the alias rule instead of calling it a formatting style.
- **Compound assignment and mutation syntax.** List what exists: `=`, `+=`, `-=`, `*=`, `/=`, `%=`; and what does not: `++`, `--`, `&&=`, `||=`. Say that maps have `get`, `insert`, `update`, and `remove` rather than index assignment, and that `map = map.insert(key, value)` is the ordinary form.

## Tests for the guides
- Each example is compiled and run by the documentation checks, on both targets where the guide shows both.
- A reader who has not seen the language should find the answer to each question above from the guide alone, without reading the specification.
- Existing examples and library documentation do not contradict these explanations, especially where they show `local` in a public signature or use a tuple in a codec.
