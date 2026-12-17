# Asterion

Asterion is a small, strictly typed language for applications. Its main idea: **every function says what it can do.**

```ml
fn total(order: Order) -> i32                                  // only calculates
fn load(id: OrderId) -> Order / {Store}                        // may use the store
fn pay(order: Order) -> Receipt / {Payments, Fail[PayError]}   // may take money, and may fail
```

## Principles
1. **Make illegal states impossible to write.** Types describe what can exist, and `match` has to cover every case.
2. **Side effects are visible.** A function without `/ {...}` only calculates. The type of `main` lists everything the program can do to the outside world.
3. **Control is optional.** Ordinary code needs no thought about memory. The words `local` and `kept`, which say whether a value may be kept, are only needed by libraries and special cases.
4. **Nothing is lost by accident.** Ignoring a result is an error, and cleanup with `defer` always runs.
5. **Small.** A feature has to earn its place in a real program, and there is one way to do each thing.

## What One Idea Replaces
Effects do the work of several features in other languages:

| Elsewhere | In Asterion |
|---|---|
| Exceptions | The effect `Fail` |
| Passing in services, and dependency injection | An effect such as `Store`, and a handler for it |
| Mocks in tests | A different handler for the same effect |
| `async` and `await` | An effect as well, see `later/tasks.md` |

## What Asterion Does Not Have
- `null`, and exceptions that the type does not mention
- Classes and inheritance
- Automatic conversions between types
- Default arguments, and several functions with the same name
- Modules that import each other in a circle
- Macros

## Where Things Are
| Place | Content |
|---|---|
| `../docs/` | Explanations, to read first |
| `spec/` | Exactly what the language does |
| `later/` | Ideas that are worked out but not part of the language now |
| `plan.md` | What happens next |
| `effects.md` | Which effects there are, and which work |
| `engineering.md` | How we build the compiler |
| `decisions/` | Why things are the way they are |
| `examples/` | Larger programs. Some use ideas from `later/` |
| `formal/` | Proofs about the riskiest parts, in Lean |
