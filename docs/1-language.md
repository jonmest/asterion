# The Language

What Asterion looks like, from simple to special. Most programs need only parts 1 to 4.

The compiler can already check parts 1 and 2. Parts 3 to 5 are designed, but the compiler only reads them.

## 1. Data
A **record** has several values together. A **sum type** is one of several cases, called variants.

```ml
type Order = { id: i32, total: i32 }

type Problem =
  | Empty
  | TooExpensive { limit: i32 }
```

There is no `null`. A value that may be missing is an `Option`: `Some(5)` or `None`.

Nothing changes after it was created. This makes a new order and leaves the old one alone:

```ml
fn discount(order: Order) -> Order {
  { order with total: order.total - 5 }
}
```

## 2. Functions and `match`
The last line of a function is its result. `match` looks at which case a value is.

```ml
fn describe(problem: Problem) -> String {
  match problem {
    Empty => "The order is empty."
    TooExpensive { limit } if limit < 50 => "Far too expensive."
    TooExpensive { .. } => "Too expensive."
  }
}
```

If you forget a case, the compiler says which one. When you add a variant later, it shows you every place that has to handle it.

You can call a function in three ways. They mean the same:

```ml
let a = discount(order)
let b = order.discount()     // works for functions in the module that defines Order
let c = order |> discount()  // works for every function
```

## 3. Effects
A function that only calculates is called **pure**. Everything else has to be written after a `/`:

```ml
effect Store {
  fn load(id: i32) -> Order
  fn save(order: Order) -> Unit
}

fn apply_discount(id: i32) -> Unit / {Store} {
  let order = Store.load(id)
  Store.save(order.discount())
}
```

`effect Store` lists what can be asked for. It does not say how it is done. `apply_discount` says: whoever calls me has to provide a `Store`.

Providing it is the job of a **handler**. This one always gives the same order, which is enough for a test:

```ml
test "a discount is saved" {
  let mut saved = 0
  handle apply_discount(1) {
    Store.load(id) => resume(Order { id, total: 20 })
    Store.save(order) => {
      saved = order.total
      resume(())
    }
  }
  assert(saved == 15)
}
```

`resume(x)` means: go back to where `Store.load` was called, and continue there with `x`.

The real program uses a different handler, one that talks to a database. `apply_discount` stays the same. This is why Asterion needs no mocks and no dependency injection.

## 4. Failure
Failure is an effect too. It is called `Fail`:

```ml
fn check(order: Order) -> Order / {Fail[Problem]} {
  if order.total == 0 { Fail.raise(Empty) }
  order
}
```

`Fail.raise` does not come back. The handler for `Fail` does not call `resume`, so the rest of the function never runs.

There is also `Result`, for failures that you want to keep as a value: `Ok(order)` or `Err(Empty)`. You can go from one to the other:

```ml
let result = Result.catch(|| check(order))   // Fail becomes a Result
let order = result?                          // a Result becomes Fail again
```

Having both is not ideal. It is the first thing on [the plan](../design/plan.md).

Cleanup is written with `defer`. It runs when the block ends, also after a failure:

```ml
let file = open(path)
defer file.close()
```

A bug in the program, such as dividing by zero, is not a failure but a **panic**. It ends the program and cannot be caught.

## 5. `local` and `once`
You may never write these words yourself, but you will see them in libraries.

**`local` means: use it, but do not keep it.**

```ml
let order = transaction(|tx| tx.load(1))   // fine
let saved = transaction(|tx| tx)           // error: tx ends with the transaction
```

The signature of `transaction` says so: its `body` gets a `local Tx`.

```ml
fn transaction[T, E](body: fn(local Tx) -> T / E) -> T / {Db | E}
```

A function that you pass to another one is `local` automatically. Here, `map` uses `change`, but cannot keep it:

```ml
fn map[A, B, E](items: List[A], change: fn(A) -> B / E) -> List[B] / E
```

Some functions have to keep it. They write `kept`:

```ml
fn button(text: String, on_click: kept fn() -> Unit) -> Button
```

**`once` means: this function may be called only once.** `resume` is the most important example. Continuing the same code twice would also run its cleanup twice.

## What Is Missing
Tasks that run at the same time, JSON, packages, remote calls, and JavaScript or machine code as output. They are ideas for later, in [`design/later/`](../design/later).
