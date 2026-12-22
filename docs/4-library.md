# The standard library

What every program can use, module by module: each public type, effect, trait, and function with the comment above it. Under each type, `Traits:` lists the public traits that it implements, derived or written anywhere in the library. A function of the module of a type is called on a value, so `text.trim()` is `trim` of `std/string` (`[EXP-39]`). For the page library `ui` of the examples, see [its page](6-ui.md).

This page is generated from `stdlib/src/` by `cargo xtask codegen`. Do not edit it.

## The prelude: what needs no import
What every module can use without importing it. It also has the effect `Console` and the functions `print` and `print_line` of `std/console`.

- `ExitCode`, an opaque type. The code a program ends with, from 0 to 255. `main` may return it. Traits: `Eq`.
- `Range[T]`, an opaque type. Whole numbers from one to another. `a..b` is without the upper end, and `a..=b` is with it. Traits: `Iter`.

```ml
/// A value that may be missing.
pub type Option[T] =
  | Some(T)
  | None
  deriving (Eq, Debug)
// Traits: Eq, Debug, Arguments, FromField, ToAttribute, FromAttribute, Encode, Decode, ToPart, FromColumn

/// The result of something that can fail.
pub type Result[T, E] =
  | Ok(T)
  | Err(E)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How two values compare.
pub type Ordering =
  | Less
  | Equal
  | Greater
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Debug

/// Types whose values can be equal. `==` and `!=` call it.
pub trait Eq {
  fn eq(local self, other: local Self) -> Bool
}

/// Types whose values have an order. `<`, `<=`, `>`, and `>=` call it.
pub trait Ord: Eq {
  fn compare(local self, other: local Self) -> Ordering
}

/// Types whose values can be added. `+` calls it.
pub trait Add {
  fn add(self, other: Self) -> Self
}

/// Types whose values can be subtracted. `-` calls it.
pub trait Sub {
  fn sub(self, other: Self) -> Self
}

/// Types whose values can be multiplied. `*` calls it.
pub trait Mul {
  fn mul(self, other: Self) -> Self
}

/// Types whose values can be divided. `/` calls it.
pub trait Div {
  fn div(self, other: Self) -> Self
}

/// Types whose values can be divided with a remainder. `%` calls it, and returns the remainder.
pub trait Rem {
  fn rem(self, other: Self) -> Self
}

/// Types whose values can be negated. `-` in front of a value calls it.
pub trait Neg {
  fn neg(self) -> Self
}

/// Types whose values can be written as text for people. `"${value}"` calls it.
pub trait Display {
  fn display(local self) -> String
}

/// Types whose values can be written as text for developers. It looks like the code that creates
/// the value.
pub trait Debug {
  fn debug(local self) -> String
}

/// Types that `for` can go through.
pub trait Iter {
  type Item
  type State
  /// Where a loop begins.
  fn start(self) -> Self.State
  /// The next element and the state after it, or `None` at the end.
  fn next(self, state: Self.State) -> Option[(Self.Item, Self.State)]
}

/// Functions with this effect can fail. `try` catches the failure.
pub effect Fail[E] {
  fn raise(err: E) -> Never
}

/// In `[E: NoFail]`, the effects that `E` stands for cannot fail.
pub trait NoFail {}

/// Whole numbers whose values can be added with a check for overflow.
pub trait CheckedAdd {
  /// The sum of two values, or `None` if it does not fit.
  fn try_add(self, other: Self) -> Option[Self]
}
```

```ml
/// The exit code with this number, which is from 0 to 255. Panics for another number.
fn exit_code(code: i32) -> ExitCode

/// The number of an exit code, from 0 to 255.
fn exit_number(code: local ExitCode) -> i32

/// Stops the program, because it has a bug. The message also says where the call is.
fn panic(message: local String) -> Never

/// Stops the program if `condition` is false. The message says where the call is and how it is
/// written, and for a comparison of values with `Debug`, what the values are.
fn assert(condition: Bool) -> Unit
```

## `std/args`
Options, arguments, and commands of a program, read into a type of its own, and their help.

Works only in native programs (`[PKG-03]`).

- `Reader[T]`, an opaque type. How a value is read. `value` makes one from a function that reads text.
- `Described`, an opaque type. A field: its name on the command line, what is said about it, and what there is to give for it. The name is empty for what a variant holds without a name.
- `Variant`, an opaque type. A variant, as `deriving (Arguments)` describes it: its name in the code and as a command.
- `Part[T]`, an opaque type. A field that `deriving (Arguments)` reads. Traits: `Eq`, `Debug`.
- `Given`, an opaque type. What was given: the texts for each name, the commands that are not read yet, and what the next value is read from.
- `Program`, an opaque type. A program: its name, and what the types of its options do not say.

```ml
/// Types that arguments can be read as. `deriving (Arguments)` writes it for a record, whose fields
/// are the options, and for a sum type, whose variants are commands or the choices of an option. A
/// type that is read from one text needs only one line: `value(parse)`.
pub trait Arguments {
  /// How a value is read, and what the help says about it.
  fn reader() -> Reader[Self]
}

/// Why the arguments give no options.
pub type Stop =
  /// Somebody asked for help, which this is.
  | Help(String)
  /// Somebody asked for the version, which this is.
  | Version(String)
  /// The one thing that is wrong, and how to get help.
  | Wrong(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Reads a value with a function that takes one text, such as `i32.parse`.
fn value[T, X: Display](read: kept fn(String) -> T does Fail[X]) -> Reader[T]

/// The field `name` of a record, for `deriving (Arguments)`. `about` is the comment above it.
fn part[T: Arguments](name: String, about: String) -> Part[T]

/// The description of a field, for `deriving (Arguments)`.
fn described[T](part: Part[T]) -> Described

/// The value of a field, for `deriving (Arguments)`.
fn take[T](part: Part[T], given: Given) -> T does Fail[String]

/// The reader of a record that `make` makes, for `deriving (Arguments)`.
fn record[T](
  about: String,
  parts: Array[Described],
  make: kept fn(Given) -> T does Fail[String],
) -> Reader[T]

/// A variant with what it holds, for `deriving (Arguments)`.
fn variant(name: String, about: String, parts: Array[Described]) -> Variant

/// The reader of a sum type, for `deriving (Arguments)`. `make` gets the name of the variant.
fn choice[T](
  about: String,
  variants: Array[Variant],
  make: kept fn(String, Given) -> T does Fail[String],
) -> Reader[T]

/// Ends the `match` of a derived `Arguments`, which has an arm for each variant.
fn unknown(name: String) -> Never

/// A program with the name that its help shows.
fn program(name: String) -> Program

/// Adds the option `--version`, which shows the name and this version.
fn version(program: Program, version: String) -> Program

/// Lets a letter stand for a field: `short("loud", 'l')` for `-l`.
fn short(program: Program, field: String, letter: Char) -> Program

/// The text that a field is read from if nothing is given, which the help shows.
fn default(program: Program, field: String, text: String) -> Program

/// The environment variable that a field is read from if the arguments do not have it.
fn variable(program: Program, field: String, name: String) -> Program

/// Lets the values of a field be given without its name, as the files of `cat a.txt b.txt`.
fn positional(program: Program, field: String) -> Program

/// Reads the arguments that the program was started with, and runs `body` with what they say. If
/// they are wrong, it writes why to the standard error and gives the exit code 2, and for `--help`
/// and `--version` it writes the text to the standard output and gives 0.
fn run[T: Arguments, E](
  program: Program,
  body: fn(T) -> ExitCode does E,
) -> ExitCode does Env, Console, StandardError, E

/// Reads arguments as `run` does, without any effect and without environment variables.
fn parse[T: Arguments](program: Program, arguments: Array[String]) -> Result[T, Stop]

/// Reads arguments as `parse` does, with these names and values of environment variables.
fn parse_with[T: Arguments](
  program: Program,
  arguments: Array[String],
  variables: Array[(String, String)],
) -> Result[T, Stop]
```

## `std/array`
Arrays, whose elements can be read by their position.

```ml
/// The number of elements.
fn len[T](items: local Array[T]) -> usize

/// Whether the array has no elements.
fn is_empty[T](items: local Array[T]) -> Bool

/// The element at a position, which is counted from zero, or `None` if the position is not in the
/// array. `items[position]` panics instead.
fn get[T](items: local Array[T], position: usize) -> Option[T]

/// The first element, or `None` if the array is empty.
fn first[T](items: local Array[T]) -> Option[T]

/// The last element, or `None` if the array is empty.
fn last[T](items: local Array[T]) -> Option[T]

/// The first element for which `condition` is true, or `None` if none fits.
fn find[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Option[T] does E

/// The position of the first element for which `condition` is true, counted from zero, or `None`
/// if none fits.
fn position[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> Option[usize] does E

/// Whether `condition` is true for at least one element.
fn any[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Bool does E

/// Whether `condition` is true for every element.
fn all[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Bool does E

/// How many elements make `condition` true.
fn count[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> usize does E

/// Whether `item` is one of the elements.
fn contains[T: Eq](items: local Array[T], item: local T) -> Bool

/// The smallest element, or `None` if the array is empty. If several are equal, it gives the first
/// one.
fn min[T: Ord](items: local Array[T]) -> Option[T]

/// The largest element, or `None` if the array is empty. If several are equal, it gives the first
/// one.
fn max[T: Ord](items: local Array[T]) -> Option[T]

/// Changes each element.
fn map[A, B, E](items: local Array[A], change: fn(A) -> B does E) -> Array[B] does E

/// Keeps the elements for which `condition` is true.
fn filter[T, E](items: local Array[T], condition: fn(T) -> Bool does E) -> Array[T] does E

/// Changes each element into an array, and joins the results in order.
fn flat_map[A, B, E](
  items: local Array[A],
  change: fn(A) -> Array[B] does E,
) -> Array[B] does E

/// Combines all elements into one value. It begins with `start`, and adds one element at a time.
fn fold[T, R, E](items: local Array[T], start: R, combine: fn(R, T) -> R does E) -> R does E

/// An array with the elements of `items`, and then those of `others`.
fn concat[T](items: local Array[T], others: local Array[T]) -> Array[T]

/// An array with the same elements in the opposite order.
fn reverse[T](items: local Array[T]) -> Array[T]

/// The first `count` elements, or all elements if there are fewer. Others that have the array
/// keep it as it was, but `items = items.take(count)` makes it shorter in place when nothing but
/// the variable can reach it.
fn take[T](items: local Array[T], count: usize) -> Array[T]

/// The elements after the first `count`, or an empty array if there are fewer.
fn skip[T](items: local Array[T], count: usize) -> Array[T]

/// Pairs of elements from both arrays, up to the end of the shorter one.
fn zip[A, B](items: local Array[A], others: local Array[B]) -> Array[(A, B)]

/// Pairs of each element's position, counted from zero, and the element itself.
fn enumerate[T](items: local Array[T]) -> Array[(usize, T)]

/// The elements ordered from smallest to largest. Equal elements keep their order.
fn sort[T: Ord](items: local Array[T]) -> Array[T]

/// The elements ordered by `compare`. Equal elements keep their order.
fn sort_by[T](items: local Array[T], compare: fn(T, T) -> Ordering) -> Array[T]

/// An array with the same elements, and `item` at the end. Others that have the array keep it as
/// it was. `items = items.push(item)` in a loop takes time in proportion to the length: when
/// nothing but the variable can reach the array, it gets longer in place instead of being copied.
fn push[T](items: local Array[T], item: T) -> Array[T]

/// An array with `item` at `position`, and the other elements as they are. Others that have the
/// array keep it as it was, but `items = items.set(i, item)` and `items[i] = item` change it in
/// place when nothing but the variable can reach it. Panics if the position is not in the array;
/// `checked_set` gives `None` instead.
fn set[T](items: local Array[T], position: usize, item: T) -> Array[T]

/// The elements from `from` up to, but not including, `to`. Panics if `from` is larger than `to`,
/// or `to` is larger than the length; `checked_slice` gives `None` instead.
fn slice[T](items: local Array[T], from: usize, to: usize) -> Array[T]

/// `set`, or `None` if the position is not in the array.
fn checked_set[T](items: local Array[T], position: usize, item: T) -> Option[Array[T]]

/// `slice`, or `None` if `from` is larger than `to`, or `to` is larger than the length.
fn checked_slice[T](items: local Array[T], from: usize, to: usize) -> Option[Array[T]]

/// A list with the same elements.
fn to_list[T](items: local Array[T]) -> List[T]

/// The first value that `change` gives as `Some`, or `None` if it never does.
fn find_map[A, B, E](
  items: local Array[A],
  change: fn(A) -> Option[B] does E,
) -> Option[B] does E

/// Changes each element into an `Option`, and keeps the values of the `Some` ones.
fn filter_map[A, B, E](
  items: local Array[A],
  change: fn(A) -> Option[B] does E,
) -> Array[B] does E

/// An array with the elements of each inner array, in order.
fn flatten[T](items: local Array[Array[T]]) -> Array[T]

/// A pair of the elements for which `condition` is true and those for which it is false, each in
/// order.
fn partition[T, E](
  items: local Array[T],
  condition: fn(T) -> Bool does E,
) -> (Array[T], Array[T]) does E

/// The elements ordered by the key that `key` gives. Elements with equal keys keep their order.
fn sort_by_key[T, K: Ord](items: local Array[T], key: fn(T) -> K) -> Array[T]

/// The smallest element by `compare`, whose function has no effects, or `None` if the array is
/// empty. If several are equal, it gives the first one.
fn min_by[T](items: local Array[T], compare: fn(T, T) -> Ordering) -> Option[T]

/// The largest element by `compare`, whose function has no effects, or `None` if the array is
/// empty. If several are equal, it gives the first one.
fn max_by[T](items: local Array[T], compare: fn(T, T) -> Ordering) -> Option[T]

/// The total of all elements with `+`, or `None` if there are no elements. Panics if an addition
/// does not fit; `checked_sum` gives `None` instead.
fn sum[T: Add](items: local Array[T]) -> Option[T]

/// `sum`, or `None` if an addition does not fit.
fn checked_sum[T: CheckedAdd](items: local Array[T]) -> Option[T]

/// The elements joined with `separator` between them.
fn join(items: local Array[String], separator: local String) -> String
```

## `std/async`
Waiting and running tasks without using the processor.

- `Scope[E]`, an opaque type. A scope that runs tasks with the handlers for `E` and ends only after all of them do.
- `Task[T]`, an opaque type. A task whose result has type `T`.
- `Lock`, an opaque type. A lock that lets only one task at a time run code under it.
- `Channel[T]`, an opaque type. A line of values of type `T` that tasks send each other, made for a scope.
- `Publisher[T]`, an opaque type. Values that go to every task that subscribed, each through a channel of its own, made for a scope.

```ml
/// Waiting for a timer.
pub effect Async {
  /// Waits for at least `duration`. A negative duration is as long as none.
  fn sleep(duration: Duration) -> Unit
}

/// What `send` raises when the channel is closed.
pub type Closed = | Closed
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// Runs `body` with a new scope, and waits until `body` and every task in the scope have ended.
fn scope[T, E](body: fn(local Scope[E]) -> T does (Async, E)) -> T does (Async, E)

/// Starts `task` in `scope` and gives a `Task` to wait for its result.
fn spawn[T, E](
  scope: local Scope[E],
  task: kept fn() -> T does (Async, E),
) -> Task[T] does Async

/// Starts `task` in `scope` without returning a value to wait on.
fn start[E](scope: local Scope[E], task: kept fn() -> Unit does (Async, E)) -> Unit does Async

/// Waits until `task` ends and gives its result.
fn wait[T](task: Task[T]) -> T does Async

/// Stops the task if it has been cancelled, and lets other tasks take a turn.
fn check() -> Unit does Async

/// Runs `body` and gives `Some` with its result, or cancels `body` and gives `None` when `limit`
/// is up.
fn timeout[T, E](
  limit: Duration,
  body: fn() -> T does (Async, E),
) -> Option[T] does (Async, E)

/// Runs `body` with tasks taking turns in start order and a clock that jumps to the next timer.
fn simulate[T, E](body: fn() -> T does (Async, E)) -> T does E

/// Makes a lock that lets only one task at a time run code under it.
fn lock() -> Lock does Async

/// Waits until no other task runs code under `lock`, runs `body`, and gives its result.
fn alone[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> T does (Async, E)

/// Makes a channel in `scope` in which up to `capacity` values can wait. The channel is closed
/// when the scope ends.
fn channel[T, E](scope: local Scope[E], capacity: usize) -> Channel[T] does Async

/// Puts `value` into `channel`, and first waits while the channel is full. Raises `Closed` if the
/// channel is closed.
fn send[T](channel: Channel[T], value: T) -> Unit does (Async, Fail[Closed])

/// Takes the oldest value out of `channel`, and first waits while the channel is empty. Gives
/// `None` once the channel is closed and empty.
fn receive[T](channel: Channel[T]) -> Option[T] does Async

/// Closes `channel`: no value can be sent any more, and the values in it can still be received.
fn close[T](channel: Channel[T]) -> Unit does Async

/// Puts `value` into `channel` if a task waits for it or there is room, and never waits. Gives
/// whether the value went in: `false` if the channel is full or closed.
fn try_send[T](channel: Channel[T], value: T) -> Bool does Async

/// Makes a publisher in `scope`. When the scope ends, the channels of its subscribers are closed.
fn publisher[T, E](scope: local Scope[E]) -> Publisher[T] does Async

/// A channel in which up to `capacity` of the values that `publisher` publishes from now on wait.
/// Closing it ends the subscription.
fn subscribe[T](publisher: Publisher[T], capacity: usize) -> Channel[T] does Async

/// Puts `value` into the channel of every subscriber, and never waits. A subscriber whose channel
/// is full is dropped: its channel is closed, so it gets the values in it and then `None`.
fn publish[T](publisher: Publisher[T], value: T) -> Unit does Async

/// The number of subscribers whose channels are open.
fn subscribers[T](publisher: Publisher[T]) -> usize does Async
```

## `std/aws`
What every service of AWS asks for: keys, and requests that are signed with them.

Works only in native programs (`[PKG-03]`).

- `Keys`, an opaque type. Keys that requests are signed with. The secret one is in no text that this module makes. Traits: `Eq`, `Debug`.

```ml
/// Where keys come from.
pub type Source =
  /// These, which do not change.
  | Given(Keys)
  /// The address in a container that gives the temporary keys of its role, and what to say there
  /// in the header `authorization`.
  | Container { url: String, token: Option[String] }
  /// The address in a virtual machine that gives the temporary keys of its role, which is
  /// `http://169.254.169.254`.
  | Machine(String)
  deriving (Eq)
// Traits: Eq

/// Why there are no keys or no region.
pub type AwsError =
  /// The environment does not say it, with the names of the variables that would.
  | NotSet(String)
  /// The address in the container or the virtual machine gave no keys.
  | NoKeys(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// The keys that requests are signed with now.
pub effect AwsKeys {
  /// The keys. Temporary ones are loaded when they are needed first, and again some minutes before
  /// they end.
  fn current() -> Keys does Fail[AwsError]
  /// Says that AWS refused `keys` because their time was over. Gives whether there can be others.
  fn refused(keys: Keys) -> Bool
}
```

```ml
/// Keys from their two parts, which AWS calls the access key and the secret access key.
fn keys(id: String, secret: String) -> Keys

/// Temporary keys, which AWS gives together with a session token.
fn with_session(keys: Keys, session: String) -> Keys

/// The region that `AWS_REGION` or `AWS_DEFAULT_REGION` names.
fn region_from_env() -> String does Env, Fail[AwsError]

/// Where the environment says that the keys come from: `AWS_ACCESS_KEY_ID` and
/// `AWS_SECRET_ACCESS_KEY`, with `AWS_SESSION_TOKEN` for temporary ones, or else the container, or
/// else the virtual machine.
fn source_from_env() -> Source does Env, Fail[AwsError]

/// Whether the text can be the name of a region. It becomes a part of the address that gets the
/// request, so it has only letters of English, digits, and `-`.
fn is_region(text: local String) -> Bool

/// Runs `body` with the keys of `source`. Temporary ones are kept, and tasks that need new ones at
/// the same time ask for them once. Keys that are about to end are used until then, so an address
/// that does not answer stops nothing before.
fn with_keys[T, E](
  source: Source,
  body: fn() -> T does (AwsKeys, E),
) -> T does Http, Async, Clock, E

/// The request with a signature of AWS (Signature Version 4) for a service such as `dynamodb` or
/// `s3`, and with the header `x-amz-date`. The signature covers every header that the request has, so
/// it is the last step before sending. For `s3`, the request also gets the digest of its body in the
/// header `x-amz-content-sha256`, with which the server checks the body. AWS never points to another
/// address, so an answer that does is not followed: whoever is there would get the body and the
/// session token.
fn sign(
  request: Request,
  keys: local Keys,
  region: local String,
  service: local String,
  time: Time,
) -> Request

/// The URL of `request` with a signature in its query, so that who has no keys can send the request
/// for `length` from `time` on, such as a browser. Temporary keys can end before that. Whoever sends
/// it sends the same method and the same headers. The body is not signed.
fn sign_url(
  request: Request,
  keys: local Keys,
  region: local String,
  service: local String,
  time: Time,
  length: local Duration,
) -> String
```

## `std/cache`
Values in memory by key: each has an end, a limit on how many are kept, the least used go first, and many callers that ask for one key at the same time share one computation.

```ml
/// The answer of a cache to an ask.
pub type Lookup[V] =
  | Hit(V)
  | Miss
  | Waiting
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a cache keeps, wherever its handler keeps it.
pub effect Cache[V] {
  /// Looks for `key` at `now`. A `Hit` counts as a use; a `Miss` says that the caller computes it.
  fn begin(key: String, now: Time) -> Lookup[V]
  /// Keeps `value` under `key` until `ttl` after `now`.
  fn finish(key: String, value: V, now: Time) -> Unit
  /// Says that the computation of `key` did not finish, so another caller may try.
  fn fail(key: String) -> Unit
  /// Removes `key` from the cache.
  fn forget(key: String) -> Unit
  /// Removes all values from the cache.
  fn forget_all() -> Unit
}
```

```ml
/// Runs `body` with a cache of at most `most` values, each kept for `ttl`. Panics if `most` is
/// zero.
fn in_memory[V, T, E](
  most: usize,
  ttl: Duration,
  body: fn() -> T does (Cache[V], Clock, E),
) -> T does (Clock, E)

/// Removes `key` from the cache.
fn forget[V](key: String) -> Unit does Cache[V]

/// Removes all values from the cache.
fn forget_all[V]() -> Unit does Cache[V]

/// Gives the value under `key`. If it is not there, or its time has ended, `compute` makes it:
/// one computation for all callers that ask for the same key at the same time. If `compute` fails
/// or is stopped, nothing is kept and a waiting caller tries again.
fn get_or_compute[V, E](
  key: String,
  compute: fn() -> V does (Async, E),
) -> V does (Async, Clock, Cache[V], E)
```

## `std/char`
Functions for `Char`.

```ml
/// The number of the character in Unicode: `'a'.code()` is 97.
fn code(character: Char) -> u32

/// The character with a number in Unicode. There is none for numbers above `0x10FFFF`, and for
/// those from `0xD800` to `0xDFFF`, which are halves of a character.
fn from_code(code: u32) -> Option[Char]

/// Whether the character is one of `0` to `9`.
fn is_digit(character: Char) -> Bool

/// Whether the character is one of the spaces, tabs, and line ends that `trim` removes.
fn is_whitespace(character: Char) -> Bool

/// Whether the character is one of `a` to `z` or `A` to `Z`.
fn is_ascii_letter(character: Char) -> Bool

/// The number of the character when it is one of `0` to `9`, or `None` otherwise.
fn to_digit(character: Char) -> Option[u32]
```

## `std/clock`
The time of the system, and moments as text and as dates in UTC.

- `Time`, an opaque type. A moment: the milliseconds since the start of 1970 in UTC. Traits: `Eq`, `Ord`, `Display`, `Debug`, `Arguments`, `ToAttribute`, `FromAttribute`, `Encode`, `Decode`, `ToPart`, `FromColumn`.
- `Duration`, an opaque type. A length of time, in milliseconds. It is never negative. Traits: `Eq`, `Ord`, `Add`, `Display`, `Debug`.

```ml
/// The current time.
pub effect Clock {
  /// The moment of the call. The clock of the system can be set, so a later call can give an
  /// earlier time.
  fn now() -> Time
}

/// A day of the week. The week starts with Monday, as in ISO 8601.
pub type Weekday =
  | Monday
  | Tuesday
  | Wednesday
  | Thursday
  | Friday
  | Saturday
  | Sunday
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Debug

/// Why text could not be read as a `Time`.
pub type TimeError = { text: String, problem: TimeProblem }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// The kind of problem with text that cannot be read as a `Time`.
pub type TimeProblem =
  /// The text is not a time of RFC 3339, such as `2026-12-18T19:31:52.004Z`.
  | NotATime
  /// A part is too large, such as the month 13, or the moment is too far away for a `Time`.
  | OutOfRange
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A length of time in units, each as large as it can be: 90 minutes are 1 hour and 30 minutes.
pub type DurationParts = { days: i64, hours: i64, minutes: i64, seconds: i64, millis: i64 }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Text that is not a length of time.
pub type DurationError = { text: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The milliseconds from the start of 1970 in UTC to a moment.
fn unix_millis(time: local Time) -> i64

/// The moment that is this many milliseconds after the start of 1970 in UTC.
fn from_unix_millis(millis: i64) -> Time

/// A length of time of this many milliseconds. A negative number gives zero.
fn millis(count: i64) -> Duration

/// A length of time of this many seconds. A negative number gives zero. Panics if the milliseconds
/// do not fit an `i64`; `checked_seconds` gives `None` instead.
fn seconds(count: i64) -> Duration

/// `seconds`, or `None` if the milliseconds do not fit an `i64`.
fn checked_seconds(count: i64) -> Option[Duration]

/// A length of time of this many minutes. A negative number gives zero. Panics if the milliseconds
/// do not fit an `i64`, as `hours` and `days` do.
fn minutes(count: i64) -> Duration

/// A length of time of this many hours, of 60 minutes each. A negative number gives zero.
fn hours(count: i64) -> Duration

/// A length of time of this many days, of 24 hours each. A negative number gives zero. A day in a
/// time zone can be shorter or longer: `Date.plus_days` of `std/date` counts those.
fn days(count: i64) -> Duration

/// The units of a length of time.
fn parts(duration: local Duration) -> DurationParts

/// Reads a length of time such as `1h30m`, `2d 4h`, `1.5s`, or `250ms`: whole numbers with the
/// units `d`, `h`, `m`, `s`, and `ms`, the largest first and each at most once, with or without a
/// space between them. Only seconds can have up to three digits after a point.
fn parse_duration(text: String) -> Duration does Fail[DurationError]

/// The length of time in milliseconds.
fn to_millis(duration: local Duration) -> i64

/// `Duration + Duration`, or `None` if the result does not fit an `i64`.
fn checked_add(duration: local Duration, other: local Duration) -> Option[Duration]

/// The moment that is `duration` later. Panics if the result is not a `Time`; `checked_plus` gives
/// `None` instead.
fn plus(time: local Time, duration: local Duration) -> Time

/// `plus`, or `None` if the result is not a `Time`.
fn checked_plus(time: local Time, duration: local Duration) -> Option[Time]

/// The length of time from `earlier` to `later`, which is zero if `earlier` is the later one.
fn since(later: local Time, earlier: local Time) -> Duration

/// The start of a day in UTC, or `None` if there is no such day, as for the 30th of February, or if
/// it is too far away for a `Time`.
fn start_of(year: i32, month: i32, day: i32) -> Option[Time]

/// The year in UTC. The year before 1 is 0.
fn year(time: local Time) -> i32

/// The month in UTC, from 1 to 12.
fn month(time: local Time) -> i32

/// The day of the month in UTC, from 1 to 31.
fn day(time: local Time) -> i32

/// The hour in UTC, from 0 to 23.
fn hour(time: local Time) -> i32

/// The minute, from 0 to 59.
fn minute(time: local Time) -> i32

/// The second, from 0 to 59.
fn second(time: local Time) -> i32

/// The day of the week in UTC.
fn weekday(time: local Time) -> Weekday

/// Reads a time of RFC 3339, such as `2026-12-18T19:31:52.004Z` or `2026-12-18T21:31:52+02:00`.
/// Digits after the milliseconds are dropped, and the second 60 is the first second of the next
/// minute.
fn parse(text: String) -> Time does Fail[TimeError]
```

## `std/compress`
Making bytes smaller and back: gzip, zlib, deflate, zstd, and brotli, at once or in parts. `std/compress/zip` has files with many files in them.

Works only in native programs (`[PKG-03]`).

```ml
/// A form of smaller bytes.
pub type Format =
  /// The one that every tool and every browser reads, with a check of the bytes (RFC 1952).
  | Gzip
  /// The same inside another envelope, which HTTP calls `deflate` (RFC 1950).
  | Zlib
  /// The inside of both, without an envelope (RFC 1951).
  | Deflate
  /// Fast, for files and between services (RFC 8878). Packing has one level, whatever `level` says.
  | Zstd
  /// The smallest for text, for browsers (RFC 7932).
  | Brotli
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How much work packing is. More work makes fewer bytes.
pub type Level =
  | Fast
  | Usual
  /// For bytes that are packed once and read often. It can take a hundred times as long as `Fast`.
  | Small
  deriving (Eq, Debug)
// Traits: Eq, Ord, Display, Debug

/// Why bytes could not be unpacked.
pub type CompressError =
  /// They are not whole bytes of this form, with the reason.
  | Broken { format: Format, reason: String }
  /// They would become more bytes than the limit.
  | TooLarge { most: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The name of a form, such as `gzip`.
fn name(format: Format) -> String

/// The bytes in a smaller form.
fn pack(format: Format, bytes: local Array[u8], level: Level = Usual) -> Array[u8]

/// The bytes that `pack` or another program made smaller. Fails with `TooLarge` if they become more
/// than `most`, so that a few bytes from somebody else cannot fill the memory.
fn unpack(
  format: Format,
  bytes: local Array[u8],
  most: usize = 16777216,
) -> Array[u8] does Fail[CompressError]

/// Packs bytes that come in parts. `body` gets a function that takes the next part, and `out` gets
/// the smaller bytes as they are made. It keeps at most about 1 MiB of them in memory:
/// `with write = compress.pack_parts(Gzip, fn(part) http.write(out, part))`
fn pack_parts[T, E](
  format: Format,
  out: fn(Array[u8]) -> Unit does E,
  level: Level = Usual,
  body: fn(fn(Array[u8]) -> Unit does E) -> T does E,
) -> T does E

/// Unpacks bytes that come in parts, as `pack_parts` packs them. `out` gets at most 64 KiB at once.
/// Fails with `TooLarge` before `out` gets more than `most` bytes, and with `Broken` when it finds
/// that the bytes are, which can be after `out` got some of them.
fn unpack_parts[T, E](
  format: Format,
  out: fn(Array[u8]) -> Unit does (Fail[CompressError], E),
  most: usize = 1073741824,
  body: fn(fn(Array[u8]) -> Unit does (Fail[CompressError], E)) -> T does (Fail[CompressError], E),
) -> T does Fail[CompressError], E

/// The CRC-32 of `bytes`, which finds bytes that were changed by accident. It finds nothing that
/// somebody changed on purpose: `std/crypto/digest` does. For bytes in parts, `before` is the CRC-32
/// of those that came first.
fn crc32(bytes: local Array[u8], before: u32 = 0) -> u32
```

## `std/compress/zip`
Zip files: what is in them, reading and writing one file of them after the other, and unpacking them into a folder. A name that leads out of that folder is refused.

Works only in native programs (`[PKG-03]`).

- `Archive[E]`, an opaque type. A zip file that is read. `E` is what reading its bytes needs.

```ml
/// One file in a zip file, or a folder, whose name ends with `/`.
pub type Entry = {
  /// The path, with `/` between folders.
  name: String,
  size: u64,
  /// How many bytes it takes in the zip file.
  packed: u64,
  /// When it was changed last, if the zip file says so. Old programs write their local time.
  changed: Option[Time],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a zip file could not be read or written.
pub type ZipError =
  /// The bytes are not a whole zip file, with the reason.
  | NotZip(String)
  /// The name leads out of the folder, or is one that no file can have.
  | BadName(String)
  /// The name is there twice.
  | Twice(String)
  /// There is no file with this name.
  | NotThere(String)
  /// The file with this name is kept in a way that this module does not read.
  | Unknown { name: String, reason: String }
  /// The bytes of the file with this name are broken.
  | Damaged { name: String, reason: String }
  /// The files have more bytes than the limit.
  | TooLarge { most: usize }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// Opens a zip file that is in memory.
fn open(bytes: Array[u8]) -> Archive[()] does Fail[ZipError]

/// Opens a zip file on the disk. Only its list is read now, and each file when it is asked for.
fn open_file(
  path: String,
) -> Archive[(Files, Fail[FileError])] does Files, Fail[FileError], Fail[ZipError]

/// Opens a zip file of `size` bytes that is somewhere else. `read_at` gives as many bytes of it as
/// it is asked for, from a position on, and is never asked for bytes behind the end.
fn open_parts[E](
  size: u64,
  read_at: kept fn(u64, usize) -> Array[u8] does E,
) -> Archive[E] does Fail[ZipError], E

/// The files and folders of a zip file, by name.
fn entries[E](archive: local Archive[E]) -> Array[Entry]

/// The bytes of the file `name`. Fails with `TooLarge` if it has more than `most`.
fn read[E](
  archive: local Archive[E],
  name: String,
  most: usize = 16777216,
) -> Array[u8] does Fail[ZipError], E

/// Gives `out` the bytes of the file `name`, at most 64 KiB at once. `out` can do what reading the zip
/// file needs. `Damaged` can come after `out` got everything.
fn read_parts[E](
  archive: local Archive[E],
  name: String,
  out: fn(Array[u8]) -> Unit does (Fail[ZipError], E),
  most: usize = 1073741824,
) -> Unit does Fail[ZipError], E

/// Unpacks every file into `folder`, which is created if it is missing. A file that is there already
/// is replaced. Fails with `TooLarge` before the files have more than `most` bytes together. A link
/// is a failure, because it could lead out of the folder. After a failure, the files before it are
/// there.
fn extract[E](
  archive: Archive[E],
  folder: String,
  most: usize = 1073741824,
) -> Unit does Files, Fail[FileError], Fail[ZipError], E

/// A zip file with these files, each with its name.
fn pack(files: Array[(String, Array[u8])]) -> Array[u8] does Fail[ZipError]

/// Writes a zip file in parts, which `out` gets, without a whole file in memory. `body` gets a function
/// that adds a file, with its name and a function that writes its bytes:
/// `add("letter.txt", fn(write) write("Hello".to_bytes()))`. A name that ends with `/` is a folder. All
/// files have the time `changed`, or the first day that a zip file can name.
fn pack_parts[T, E](
  out: fn(Array[u8]) -> Unit does (Fail[ZipError], E),
  changed: Option[Time] = None,
  body: fn(
    fn(
      String,
      fn(fn(Array[u8]) -> Unit does (Fail[ZipError], E)) -> Unit does (Fail[ZipError], E),
    ) -> Unit does (Fail[ZipError], E)
  ) -> T does (Fail[ZipError], E),
) -> T does Fail[ZipError], E
```

## `std/console`
The text that a program writes and reads.

```ml
/// Standard input and output.
pub effect Console {
  /// Writes text to the standard output.
  fn print(text: String) -> Unit
  /// Writes text to the standard output, and a line end after it.
  fn print_line(text: String) -> Unit
  /// The next line of the standard input, without its line end. `None` at the end of the input.
  fn read_line() -> Option[String]
  /// The rest of the standard input.
  fn read_all() -> String
}

/// The standard error, where a program writes what is about its work and not its result, such as a
/// log.
pub effect StandardError {
  /// Writes text and a line end after it, in one piece, so that lines of several tasks do not mix.
  fn print_line(text: String) -> Unit
  /// Whether the standard error is a terminal, so that a person reads the lines as they come.
  fn is_terminal() -> Bool
}
```

```ml
/// Writes the text of a value for people, its `Display`, to the standard output. The prelude has
/// this function, so `print(12)` needs no import.
fn print[T: Display](value: local T) -> Unit does Console

/// Writes the text of a value for people, its `Display`, and a line end after it. The prelude has
/// this function, so `print_line(12)` needs no import. For a value with only `Debug`, such as an
/// array, write `print_line(items.debug())`.
fn print_line[T: Display](value: local T) -> Unit does Console
```

## `std/crypto`
Cryptography where nothing is left to choose: hiding bytes, signing them, keys, digests, and bytes as text. The modules below it, such as `std/crypto/aead`, leave every choice to the program, for formats that others have set.

Works only in native programs (`[PKG-03]`).

- `Key`, an opaque type. A secret key of 32 bytes, for `seal`, `open`, and `derive`. Traits: `Debug`.
- `SigningKey`, an opaque type. The secret half of a pair of keys for signatures (Ed25519). Traits: `Debug`.
- `VerifyingKey`, an opaque type. The half that everyone can have, to check signatures with. Traits: `Eq`, `Debug`.

```ml
/// A new random key.
fn new_key() -> Key does Random

/// The key as text, to keep in a file or a variable of the environment.
fn key_to_text(key: local Key) -> String

/// The key that `key_to_text` made a text of.
fn key_from_text(text: local String) -> Option[Key]

/// The 32 bytes of the key.
fn key_to_bytes(key: local Key) -> Array[u8]

/// A key from its 32 bytes, or `None` if it has another length.
fn key_from_bytes(bytes: local Array[u8]) -> Option[Key]

/// Another key for each `purpose`, always the same one for the same purpose. So a program keeps
/// one secret, and no key is used for two things. Who has the new key cannot find `key`.
fn derive(key: local Key, purpose: local String) -> Key

/// `bytes` hidden, so that only who has the key can read them, and nobody can change them without
/// the key. The same bytes look different each time. `bound` is not hidden and not in the result,
/// but `open` needs the same: with the number of a customer there, nobody can put the sealed text of
/// one customer in the place of another one. A key is good for four thousand million calls. A handler
/// of `Random` that gives the same bytes twice shows what was sealed, so use one only with keys for
/// tests.
fn seal(
  key: local Key,
  bytes: local Array[u8],
  bound: local String = "",
) -> Array[u8] does Random

/// The bytes that `seal` hid, or `None` if the key or `bound` is another one, or if anything was
/// changed.
fn open(
  key: local Key,
  sealed: local Array[u8],
  bound: local String = "",
) -> Option[Array[u8]]

/// A new random key for signatures.
fn new_signing_key() -> SigningKey does Random

/// The key as text, to keep in a file or a variable of the environment.
fn signing_key_to_text(key: local SigningKey) -> String

/// The key that `signing_key_to_text` made a text of.
fn signing_key_from_text(text: local String) -> Option[SigningKey]

/// The other half, to give to those who check the signatures.
fn verifying_key(key: local SigningKey) -> VerifyingKey

/// The key as text, to send to others.
fn verifying_key_to_text(key: local VerifyingKey) -> String

/// The key that `verifying_key_to_text` made a text of.
fn verifying_key_from_text(text: local String) -> Option[VerifyingKey]

/// The 64 bytes of a signature, which show that who has the key has seen `bytes`.
fn sign(key: local SigningKey, bytes: local Array[u8]) -> Array[u8]

/// Whether `signature` was made of `bytes` with the other half of `key`.
fn verify(key: local VerifyingKey, bytes: local Array[u8], signature: local Array[u8]) -> Bool

/// The 32 bytes that SHA-256 makes of `bytes`. It is fast, so it is not for passwords, which
/// `std/crypto/password` is for.
fn sha256(bytes: local Array[u8]) -> Array[u8]

/// The 32 bytes that HMAC-SHA-256 makes of `bytes` with the secret `key`, as for the signature of a
/// webhook. Compare them with `is_same`.
fn hmac_sha256(key: local Array[u8], bytes: local Array[u8]) -> Array[u8]

/// Whether two arrays have the same bytes. The time it takes says nothing about where they differ,
/// so it is the way to compare what someone sent with a secret.
fn is_same(bytes: local Array[u8], others: local Array[u8]) -> Bool

/// Bytes as hexadecimal digits in small letters, two for each.
fn hex(bytes: local Array[u8]) -> String

/// The bytes that the hexadecimal digits of `written` stand for, in small or capital letters, or
/// `None` if it is not that.
fn from_hex(written: local String) -> Option[Array[u8]]

/// Bytes as base64: four characters for each three bytes, with `=` at the end where bytes are
/// missing.
fn base64(bytes: local Array[u8]) -> String

/// The same with `-` and `_` instead of `+` and `/`, and without `=`, for URLs and names of files.
fn base64_url(bytes: local Array[u8]) -> String

/// The bytes that `written` in base64 stands for, or `None` if it is not that. The `=` at the end can
/// be missing.
fn from_base64(written: local String) -> Option[Array[u8]]

/// The bytes that text of `base64_url` stands for, or `None` if it is not that.
fn from_base64_url(written: local String) -> Option[Array[u8]]
```

## `std/crypto/aead`
Hiding bytes and protecting them from changes (AEAD), where the program chooses the algorithm and the nonce, for formats that others have set. `std/crypto` has `seal` and `open`, which choose.

Works only in native programs (`[PKG-03]`).

- `Key`, an opaque type. A secret key together with its algorithm. Traits: `Debug`.

```ml
/// An algorithm. Each has a nonce of 12 bytes, and adds 16 bytes to what it hides.
pub type Algorithm =
  /// AES in the mode GCM with a key of 16 bytes.
  | Aes128Gcm
  /// AES in the mode GCM with a key of 32 bytes.
  | Aes256Gcm
  /// ChaCha20 with Poly1305 (RFC 8439), with a key of 32 bytes.
  | ChaCha20Poly1305
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// How many bytes its key has.
fn key_length(algorithm: Algorithm) -> usize

/// A new random key.
fn new_key(algorithm: Algorithm) -> Key does Random

/// A key from its bytes, or `None` if the algorithm has keys of another length.
fn key(algorithm: Algorithm, bytes: local Array[u8]) -> Option[Key]

/// The bytes of the key.
fn key_to_bytes(key: local Key) -> Array[u8]

/// `bytes` hidden, with the 16 bytes at the end that protect them and `bound`, which is not hidden
/// and can be empty. `None` if `nonce`
/// does not have 12 bytes. Never use a nonce twice with one key: who sees two such results can find
/// out what was hidden and change it unseen. Count the nonces, or make them with `Random.bytes(12)`
/// and use one key for at most four thousand million calls. The nonce is no secret, so it is sent
/// along.
fn seal(
  key: local Key,
  nonce: local Array[u8],
  bytes: local Array[u8],
  bound: local Array[u8],
) -> Option[Array[u8]]

/// The bytes that `seal` hid, or `None` if the key, the nonce, or `bound` is another one, or if
/// anything was changed.
fn open(
  key: local Key,
  nonce: local Array[u8],
  sealed: local Array[u8],
  bound: local Array[u8],
) -> Option[Array[u8]]
```

## `std/crypto/agreement`
Agreeing on a secret with someone whose public key is known, and making keys of a secret (HKDF), with the keys of `std/crypto/keys`.

Works only in native programs (`[PKG-03]`).

```ml
/// The secret that both sides get, each from its own private key and the public key of the other
/// one: 32 bytes for `X25519` and `P256`, 48 for `P384`. `None` if the keys are not of the same one
/// of these kinds, or if `public` is not a point of the curve. The bytes are not random enough to
/// be a key, so they go through `hkdf` first.
fn shared_secret(private: local PrivateKey, public: local PublicKey) -> Option[Array[u8]]

/// `length` bytes made of a secret with HKDF (RFC 5869): others for another `info`, which says what
/// they are for, and for another `salt`, which can be empty. `None` for no bytes, for more than 255 times those of the digest, and for `Sha1`.
/// It is fast, so the secret cannot be a password, which `std/crypto/password` has `key` for.
fn hkdf(
  hash: Hash,
  secret: local Array[u8],
  salt: local Array[u8],
  info: local Array[u8],
  length: usize,
) -> Option[Array[u8]]

/// A key of `length` bytes for both sides: `shared_secret` and `hkdf` with SHA-256 in one step. The
/// same pairs give the same key again for the same `info`, so it names the use and the direction, and
/// has both public keys in an order that both sides know: several public keys can give one secret.
fn agreed_key(
  private: local PrivateKey,
  public: local PublicKey,
  info: local Array[u8],
  length: usize = 32,
) -> Option[Array[u8]]
```

## `std/crypto/digest`
Digests of bytes with an algorithm that the program chooses, and the same with a secret key (HMAC), at once or in parts.

Works only in native programs (`[PKG-03]`).

- `Unfinished`, an opaque type. A digest whose bytes come in parts, such as those of a large file.

```ml
/// An algorithm for digests.
pub type Hash =
  /// 32 bytes. The usual one.
  | Sha256
  /// 48 bytes.
  | Sha384
  /// 64 bytes.
  | Sha512
  /// 20 bytes, for old formats that ask for it. People have made two files with the same SHA-1, so
  /// it does not show that a file is the right one.
  | Sha1
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Its name, such as `sha256`.
fn name(hash: Hash) -> String

/// How many bytes its digests have.
fn length(hash: Hash) -> usize

/// The digest of `bytes`. It is fast, so it is not for passwords, which `std/crypto/password` is for.
fn of(hash: Hash, bytes: local Array[u8]) -> Array[u8]

/// The HMAC of `bytes` with the secret `key`, which can have any length. Only who knows the key can
/// make it. Compare it with `is_same`.
fn hmac(hash: Hash, key: local Array[u8], bytes: local Array[u8]) -> Array[u8]

/// A digest without bytes, for `add` and then `finish`.
fn start(hash: Hash) -> Unfinished

/// The same for the HMAC with the secret `key`.
fn start_hmac(hash: Hash, key: local Array[u8]) -> Unfinished

/// The digest with more bytes. `digest` stays as it is, so one start can have several ends.
fn add(digest: local Unfinished, bytes: local Array[u8]) -> Unfinished

/// The digest of all the bytes, the same as if they had come at once.
fn finish(digest: local Unfinished) -> Array[u8]

/// The 32 bytes that SHA-256 makes of `bytes`.
fn sha256(bytes: local Array[u8]) -> Array[u8]

/// The 32 bytes that HMAC-SHA-256 makes of `bytes` with the secret `key`, as for the signature of a
/// webhook. Compare them with `is_same`.
fn hmac_sha256(key: local Array[u8], bytes: local Array[u8]) -> Array[u8]

/// Whether two digests are the same. It looks at every byte, so that the time it takes says nothing
/// about the first ones.
fn is_same(digest: local Array[u8], other: local Array[u8]) -> Bool

/// Bytes as hexadecimal digits in small letters, two for each.
fn hex(bytes: local Array[u8]) -> String
```

## `std/crypto/encoding`
Bytes as text, in hexadecimal digits and in base64, and comparing them. This part of `std/crypto` works in a page as well.

```ml
/// Whether two arrays have the same bytes. The time it takes says nothing about where they differ,
/// so it is the way to compare what someone sent with a secret.
fn is_same(bytes: local Array[u8], others: local Array[u8]) -> Bool

/// Bytes as hexadecimal digits in small letters, two for each.
fn hex(bytes: local Array[u8]) -> String

/// The bytes that the hexadecimal digits of `text` stand for, in small or capital letters, or
/// `None` if it is not that.
fn from_hex(text: local String) -> Option[Array[u8]]

/// Bytes as base64: four characters for each three bytes, with `=` at the end where bytes are
/// missing.
fn base64(bytes: local Array[u8]) -> String

/// The same with `-` and `_` instead of `+` and `/`, and without `=`, for URLs and names of files.
fn base64_url(bytes: local Array[u8]) -> String

/// The bytes that `text` in base64 stands for, or `None` if it is not that. The `=` at the end can
/// be missing.
fn from_base64(text: local String) -> Option[Array[u8]]

/// The bytes that text of `base64_url` stands for, or `None` if it is not that.
fn from_base64_url(text: local String) -> Option[Array[u8]]
```

## `std/crypto/keys`
Pairs of keys for `std/crypto/signature`, `std/crypto/agreement`, and `std/crypto/token`: making them, and reading and writing them as PEM, as DER, or as plain bytes.

Works only in native programs (`[PKG-03]`).

- `PrivateKey`, an opaque type. The secret half of a pair of keys. Traits: `Debug`.
- `PublicKey`, an opaque type. The half that everyone can have. Traits: `Eq`, `Debug`.

```ml
/// What a pair of keys is for.
pub type Kind =
  /// Signatures. The usual one, small and fast.
  | Ed25519
  /// Agreeing on a secret. The usual one for that.
  | X25519
  /// Signatures (ECDSA) and agreeing on a secret (ECDH) on the curve P-256 of NIST.
  | P256
  /// The same on the larger curve P-384.
  | P384
  /// Signatures with RSA. Keys of 2048 to 4096 bits can sign, and those of up to 8192 bits can
  /// check.
  | Rsa
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The kind of a private key.
fn private_kind(key: local PrivateKey) -> Kind

/// The kind of a public key.
fn public_kind(key: local PublicKey) -> Kind

/// The other half of a pair.
fn public_key(key: local PrivateKey) -> PublicKey

/// A new random pair of keys for signatures.
fn new_ed25519() -> PrivateKey does Random

/// A new random pair of keys for agreeing on a secret.
fn new_x25519() -> PrivateKey does Random

/// A new random pair of keys on the curve P-256.
fn new_p256() -> PrivateKey does Random

/// A new random pair of keys on the curve P-384.
fn new_p384() -> PrivateKey does Random

/// A private key from its plain bytes: 32 for `Ed25519`, `X25519`, and `P256`, 48 for `P384`, and
/// the DER of PKCS#1 for `Rsa`. `None` if they are not a key of this kind.
fn private_from_bytes(kind: Kind, bytes: local Array[u8]) -> Option[PrivateKey]

/// The plain bytes of a private key, as `private_from_bytes` reads them.
fn private_to_bytes(key: local PrivateKey) -> Array[u8]

/// A public key from its plain bytes: 32 for `Ed25519` and `X25519`, the point with the byte 4 in
/// front for `P256` (65 bytes) and `P384` (97 bytes), and the DER of PKCS#1 for `Rsa`. `None` if
/// they do not have this form.
fn public_from_bytes(kind: Kind, bytes: local Array[u8]) -> Option[PublicKey]

/// The plain bytes of a public key, as `public_from_bytes` reads them.
fn public_to_bytes(key: local PublicKey) -> Array[u8]

/// An RSA key from its two numbers, the first byte first, as a JSON Web Key has them.
fn rsa_public_key(modulus: local Array[u8], exponent: local Array[u8]) -> Option[PublicKey]

/// A private key from PEM: `PRIVATE KEY`, `EC PRIVATE KEY`, or `RSA PRIVATE KEY`. `None` if there is
/// none, or if it is encrypted. `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072`
/// prints a new RSA key, which this module cannot make.
fn private_from_pem(text: local String) -> Option[PrivateKey]

/// A private key as PEM, with `PRIVATE KEY` (PKCS#8).
fn private_to_pem(key: local PrivateKey) -> String

/// A public key from PEM: `PUBLIC KEY` or `RSA PUBLIC KEY`.
fn public_from_pem(text: local String) -> Option[PublicKey]

/// A public key as PEM, with `PUBLIC KEY`.
fn public_to_pem(key: local PublicKey) -> String

/// A public key as DER (SubjectPublicKeyInfo).
fn public_to_der(key: local PublicKey) -> Array[u8]

/// A public key from DER: SubjectPublicKeyInfo, or PKCS#1 for RSA.
fn public_from_der(bytes: local Array[u8]) -> Option[PublicKey]

/// A private key as DER (PKCS#8).
fn private_to_der(key: local PrivateKey) -> Array[u8]

/// A private key from DER: PKCS#8, PKCS#1 for RSA, or the form of SEC 1 for `P256` and `P384`.
fn private_from_der(bytes: local Array[u8]) -> Option[PrivateKey]
```

## `std/crypto/password`
What a service keeps of a password.

Works only in native programs (`[PKG-03]`).

```ml
/// A function that makes a key of a password slowly, and how much work that is. The more work, the
/// fewer passwords can someone try who has stolen the hashes.
pub type Method =
  /// Argon2id (RFC 9106), which also needs much memory for each try: `memory` in KiB, at least 8 for
  /// each lane, `passes` over it, and `lanes` that could be worked on at once.
  | Argon2id { memory: u32, passes: u32, lanes: u32 }
  /// PBKDF2 with HMAC, for systems that ask for it. OWASP says at least 600000 rounds with SHA-256
  /// and 220000 with SHA-512.
  | Pbkdf2 { hash: Hash, rounds: u32 }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The method that `hash` uses: Argon2id with 19 MiB and 2 passes, as OWASP says. A later version
/// of the library can have a stronger one.
fn usual() -> Method

/// A text to keep instead of `password`, for `matches`. It has a random salt, so the same password
/// gives another text each time. It takes some hundredths of a second on purpose, and other tasks
/// run meanwhile. An `é` can be one character or two, so the same password from another keyboard can
/// be another text; the library takes it as it is.
fn hash(password: local String) -> String does Random, Async

/// The same with a method that the program chooses, or `None` if its numbers are too small or too
/// large.
fn hash_with(password: local String, method: Method) -> Option[String] does Random, Async

/// `length` bytes made of a password, to use as a key. The same password and `salt` give the same
/// key, so the salt is kept, and is 16 random bytes for each password. `None` if the numbers of the
/// method are too small or too large, for a salt below 8 bytes or a key below 4 bytes with
/// Argon2id, and for no bytes or more than 1024. Other tasks run meanwhile.
fn key(
  password: local String,
  salt: local Array[u8],
  method: Method,
  length: usize,
) -> Option[Array[u8]] does Async

/// Whether `stored` was made of `password`. It is an `Option` because the store has nothing for an
/// unknown name: `None` is `false`, and takes as long as a text of `hash`, so that nobody can find out
/// from the time which names exist. So does a text that cannot be read. A text with another method
/// takes its own time, which gives its name away until `needs_new` replaced it. It reads what `hash`
/// made in every version, and the texts of other systems for Argon2id and PBKDF2 in the usual form,
/// `$argon2id$...` and `$pbkdf2-sha256$...`. Other tasks run meanwhile.
fn matches(password: local String, stored: local Option[String]) -> Bool does Async

/// Whether `hash` should be made again, because it has less work than the usual method or another
/// function, or cannot be read. A service asks this after `matches`, when it has the password, and
/// then keeps a new hash.
fn needs_new(hash: local String) -> Bool

/// The same for a method that the program chooses. The work of Argon2id is its memory times its
/// passes, and less than 7 MiB of memory is too little unless the method has less itself.
fn needs_new_with(hash: local String, method: Method) -> Bool
```

## `std/crypto/signature`
Signatures with an algorithm that the program chooses, with the keys of `std/crypto/keys`, for formats that others have set. `std/crypto` has `sign` and `verify`, which choose Ed25519.

Works only in native programs (`[PKG-03]`).

```ml
/// How a signature is made, and how it is written.
pub type Scheme =
  /// Ed25519, for a key of that kind.
  | EdDsa
  /// ECDSA, for a key of the kind `P256` with SHA-256, or `P384` with SHA-384.
  | EcDsa(Form)
  /// RSA with the padding of PKCS#1 version 1.5, which most old formats have.
  | RsaPkcs1(Hash)
  /// RSA with the padding PSS, whose salt is as long as the digest.
  | RsaPss(Hash)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How the two numbers of a signature of ECDSA are written.
pub type Form =
  /// One after the other, each with all of its bytes, as in tokens and in WebCrypto.
  | Fixed
  /// As DER, as in certificates and in OpenSSL.
  | Der
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The signature of `bytes`, or `None` if the scheme is not one for this kind of key, or has SHA-1.
/// ECDSA and PSS take random bytes from the system itself, also under another handler of `Random`,
/// because a bad one would give the key away.
fn sign(
  key: local PrivateKey,
  scheme: Scheme,
  bytes: local Array[u8],
) -> Option[Array[u8]] does Random

/// Whether `signature` was made of `bytes` with the other half of `key` and this scheme.
fn verify(
  key: local PublicKey,
  scheme: Scheme,
  bytes: local Array[u8],
  signature: local Array[u8],
) -> Bool
```

## `std/crypto/token`
Signed tokens (JSON Web Tokens, RFC 7519): short texts that say who someone is and until when, which only the holder of a key can make.

Works only in native programs (`[PKG-03]`).

- `SigningKey`, an opaque type. A key that makes tokens. It has one algorithm, and the token has no say in it. Traits: `Debug`.
- `CheckingKey`, an opaque type. A key that checks tokens. It takes only tokens that say its own algorithm. Traits: `Debug`.

```ml
/// What a token says.
pub type Claims = {
  /// Who it is about (`sub`).
  subject: Option[String],
  /// Who made it (`iss`).
  issuer: Option[String],
  /// Who it is for (`aud`).
  audience: Array[String],
  /// When it ends (`exp`), in whole seconds.
  expires: Option[Time],
  /// When it begins (`nbf`).
  not_before: Option[Time],
  /// When it was made (`iat`).
  issued: Option[Time],
  /// Its own name (`jti`).
  id: Option[String],
  /// Everything else, in its order. A number is an `f64`, so a token with one from 2^53 on, which
  /// could stand for another one, is `Unreadable`: long numbers are text. `sign` leaves out what has
  /// a field of its own above, and a name that was there before.
  more: Array[(String, Json)],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a token was refused. Only a token whose signature is right gives another one than
/// `NotGenuine`.
pub type TokenError =
  /// None of the keys made it, it was changed, or it is not a token.
  | NotGenuine
  /// It ended at this time.
  | Expired(Time)
  /// It begins at this time.
  | NotYetValid(Time)
  /// It has no end, which the rules ask for.
  | NoEnd
  /// It is for someone else.
  | WrongAudience
  /// The key belongs to another issuer than the token names.
  | WrongIssuer
  /// It is for another use than the rules say, such as `refresh+jwt`.
  | WrongKind
  /// It is genuine, but a claim does not have the form that RFC 7519 says.
  | Unreadable
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What `check` asks of a token, besides its signature and its issuer, which the key has.
pub type Rules = {
  /// Who it must be for. `None` takes any audience, also tokens for other services.
  audience: Option[String],
  /// What it must be for (`typ`), in small or capital letters. `JWT` is also right for a token that
  /// does not say it.
  kind: String,
  /// Whether its end and its beginning are compared with the clock.
  times: Bool,
  /// Whether it must have an end.
  needs_end: Bool,
  /// How much the clock of the issuer may differ. If fresh tokens are refused, this is what to
  /// change, as to `Duration.seconds(60)`, and not `times`.
  leeway: Duration,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// A key from a secret that both sides have, for the algorithms HS256, HS384, and HS512. `None` if
/// the secret is shorter than the digest, because who has one token can then try secrets until one
/// fits. `allow_short` takes it anyway, for a system that has such a secret.
fn shared_key(
  secret: local Array[u8],
  hash: Hash = Sha256,
  allow_short: Bool = false,
) -> Option[SigningKey]

/// A key from the private half of a pair: EdDSA for `Ed25519`, ES256 for `P256`, ES384 for `P384`,
/// and RS256 for `Rsa`, or the other one that `rsa` says. `None` for `X25519`, and for SHA-1.
fn signing_key(key: PrivateKey, rsa: Option[Scheme] = None) -> Option[SigningKey]

/// A key to check the tokens of `issuer` with, from the public half of a pair, with the algorithms
/// of `signing_key`. It takes only tokens that name this issuer (`iss`), so that no issuer can speak
/// for another one when a program has the keys of several.
fn checking_key(
  key: PublicKey,
  issuer: String,
  rsa: Option[Scheme] = None,
) -> Option[CheckingKey]

/// The key that checks what `key` signs in the name of `issuer`. For a shared secret it is the same secret, which can sign
/// as well, so only those get it who may.
fn checking(key: SigningKey, issuer: String) -> CheckingKey

/// The key for the tokens of any issuer, also for those that name none.
fn of_any_issuer(key: CheckingKey) -> CheckingKey

/// The key with a name, which its tokens then have (`kid`), so that others know which of several
/// keys to check with.
fn named(key: SigningKey, id: String) -> SigningKey

/// The same for a key that checks. It takes no token that has another name.
fn checking_named(key: CheckingKey, id: String) -> CheckingKey

/// Claims about `subject` that end at `expires`, to change with `with`. Whoever has the token can
/// use it until then, and can read all of it, so it ends soon and holds no secret.
fn claims(subject: String, expires: Time) -> Claims

/// A token that says `claims`, signed with `key`. Its `kind` (`typ`) is for programs that make
/// tokens for several uses, such as `refresh+jwt`: `check` takes only the kind that it was asked for.
fn sign(claims: Claims, key: local SigningKey, kind: String = "JWT") -> String does Random

/// The rules that ask for everything: this audience, the kind `JWT`, and an end that is not over. To
/// ask for something else, change them with `with`.
fn rules(audience: String) -> Rules

/// What a token says, after its signature was checked with one of `keys`, and then the issuer of that
/// key and the rules. The key says which algorithm it is, never the token.
fn check(
  token: local String,
  keys: local Array[CheckingKey],
  rules: local Rules,
) -> Claims does Clock, Fail[TokenError]

/// What a token says, without any check: anyone can have written it. It is for finding out which
/// key to check with, or for looking at a token. `None` if it is not a token.
fn read_without_checking(token: local String) -> Option[(Json, Claims)]
```

## `std/csv`
Comma-separated values: rows from text, records from rows, and writing with quotes where they are needed. `std/csv_files` reads them from a file.

- `Row`, an opaque type. One row of CSV, with the line on which it starts, the names of the columns, and its fields. Traits: `Eq`, `Debug`.
- `Parser`, an opaque type. A parser of CSV that one text part after another can be fed into.

```ml
/// How to read or write CSV. A separator is one character; `header` says that the first row has
/// the names of the columns; `guard_formulas` puts `'` before a value that a spreadsheet could
/// take for a formula.
pub type Options = {
  separator: Char,
  header: Bool,
  guard_formulas: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why CSV could not be read or did not fit a record. For a value or a missing column, `column` is
/// its name; for a mistake in the text, it is the position in the line counted from one.
pub type CsvError = { line: usize, column: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Types that a field of CSV can be read as.
pub trait FromField {
  /// Reads a value of this type from the text of a field.
  fn from_field(text: String) -> Self does Fail[String]
}

/// Types that a row of CSV can be read as. `deriving (FromCsv)` writes it for a record: each field
/// is read from the column with its name.
pub trait FromCsv {
  /// Reads a value of this type from a row.
  fn from_csv(row: Row) -> Self does Fail[CsvError]
}
```

```ml
/// The usual options: a comma, names in the first row, and no change to formulas.
fn options() -> Options

/// The line on which `row` starts, counted from one.
fn line(row: local Row) -> usize

/// The fields of `row`, in order.
fn values(row: local Row) -> Array[String]

/// The first value of the column `name` of `row`, or `None` if there is no such column or the row
/// is shorter.
fn field(row: local Row, name: local String) -> Option[String]

/// Reads the column `name` of a row as `T`. Fails if the column is missing, is there twice, or its
/// value does not fit.
fn column[T: FromField](row: local Row, name: local String) -> T does Fail[CsvError]

/// A parser with no text yet.
fn parser(options: Options) -> Parser

/// Feeds text to the parser and gives back the parser and the rows that ended in this text.
fn feed(parser: local Parser, text: local String) -> (Parser, Array[Row]) does Fail[CsvError]

/// Ends the text. Gives the last row, if the text did not end with a line end.
fn finish(parser: local Parser) -> Array[Row] does Fail[CsvError]

/// Parses a whole text.
fn parse(text: String, options: Options) -> Array[Row] does Fail[CsvError]

/// Reads records of `T` from rows.
fn records[T: FromCsv](rows: Array[Row]) -> Array[T] does Fail[CsvError]

/// Reads records of `T` from a text.
fn parse_records[T: FromCsv](text: String, options: Options) -> Array[T] does Fail[CsvError]

/// One row as CSV text, without a line end.
fn write_row(values: Array[String], options: Options) -> String

/// Rows as CSV text, each on a line with `\r\n` at its end.
fn write(rows: Array[Array[String]], options: Options) -> String
```

## `std/csv_files`
Comma-separated values from a file, which is read in parts.

Works only in native programs (`[PKG-03]`).

```ml
/// Reads a file in parts and gives its rows.
fn read(
  path: String,
  options: Options,
) -> Array[Row] does Files, Fail[FileError], Fail[CsvError]

/// Reads records of `T` from a file read in parts.
fn read_records[T: FromCsv](
  path: String,
  options: Options,
) -> Array[T] does Files, Fail[FileError], Fail[CsvError]
```

## `std/date`
Dates, times of day, and the two together, without a time zone.  A `Date` is a day in a calendar, such as a birthday or the day of an invoice, and not a moment: it starts at another moment in each time zone. `std/zone` goes from one to the other.

- `Date`, an opaque type. A day in the Gregorian calendar: the days since the start of 1970. Traits: `Eq`, `Ord`, `Display`, `Debug`, `Encode`, `Decode`, `ToPart`, `FromColumn`.
- `TimeOfDay`, an opaque type. A time of day with milliseconds, from `00:00:00` to `23:59:59.999`: the milliseconds since midnight on the clocks. Traits: `Eq`, `Ord`, `Display`, `Debug`, `Encode`, `Decode`, `ToPart`, `FromColumn`.

```ml
/// A date and a time of day, as a calendar and a clock on a wall show them. Which moment that is
/// depends on the time zone.
pub type DateTime = { date: Date, time: TimeOfDay }
  deriving (Eq, Ord)
// Traits: Eq, Ord, Display, Debug, Encode, Decode, ToPart, FromColumn

/// A week of ISO 8601. The first week of a year is the one with the first Thursday, so the first
/// days of January can be in the last week of the year before.
pub type Week = { year: i32, number: i32 }
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug

/// Why text or numbers are not a date or a time.
pub type DateError =
  /// The text has another form than the one that was asked for, such as "a date such as
  /// `2026-12-22`".
  | NotRead { text: String, form: String }
  /// A part is too large or too small, as in the 30th of February, or does not fit the others.
  | OutOfRange { text: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The date with these numbers. The month is from 1 to 12.
fn of(year: i32, month: i32, day: i32) -> Date does Fail[DateError]

/// Reads a date such as `2026-12-22`.
fn parse(text: String) -> Date does Fail[DateError]

/// The year. The year before 1 is 0.
fn year(date: local Date) -> i32

/// The month, from 1 to 12.
fn month(date: local Date) -> i32

/// The day of the month, from 1 to 31.
fn day(date: local Date) -> i32

/// The day of the week.
fn weekday(date: local Date) -> Weekday

/// The week of ISO 8601.
fn week(date: local Date) -> Week

/// The date this many days later, or earlier if the number is negative. Panics if the result is not
/// a `Date`, whose years go to about 292 million.
fn plus_days(date: local Date, count: i64) -> Date

/// The same day this many months later, or earlier if the number is negative. If that month has no
/// such day, it is the last one of the month: one month after the 31st of January is the 28th or
/// 29th of February. Panics if the result is not a `Date`.
fn plus_months(date: local Date, count: i32) -> Date

/// The same day this many years later, or earlier if the number is negative. The 29th of February
/// becomes the 28th in a year without one. Panics if the result is not a `Date`.
fn plus_years(date: local Date, count: i32) -> Date

/// The number of days from `earlier` to `later`, which is negative if `earlier` is the later one.
fn days_since(later: local Date, earlier: local Date) -> i64

/// The time of day with these numbers.
fn time(hour: i32, minute: i32, second: i32) -> TimeOfDay does Fail[DateError]

/// The start of a day on the clocks, `00:00:00`.
fn midnight() -> TimeOfDay

/// Reads a time of day such as `09:30`, `09:30:00`, or `09:30:00.250`. Digits after the
/// milliseconds are dropped.
fn parse_time(text: String) -> TimeOfDay does Fail[DateError]

/// The time of day this long after midnight, or `None` if that is a day or more.
fn after_midnight(duration: local Duration) -> Option[TimeOfDay]

/// The length of time from midnight, on a day without a change of the clocks.
fn since_midnight(time: local TimeOfDay) -> Duration

/// The hour, from 0 to 23.
fn hour(time: local TimeOfDay) -> i32

/// The minute, from 0 to 59.
fn minute(time: local TimeOfDay) -> i32

/// The second, from 0 to 59.
fn second(time: local TimeOfDay) -> i32

/// The milliseconds of the second, from 0 to 999.
fn millis(time: local TimeOfDay) -> i32

/// Reads a date and a time of day such as `2026-12-22T09:30:00`, also without the seconds, as a
/// form in a page writes it, and with digits after a point.
fn parse_date_time(text: String) -> DateTime does Fail[DateError]

/// The date and the time of day of a moment in UTC.
fn in_utc(time: local Time) -> DateTime

/// The moment of a date and a time of day in UTC.
fn as_utc(local_time: local DateTime) -> Time
```

## `std/decimal`
Exact numbers with decimal places.

- `Decimal`, an opaque type. A number with decimal places that is exact: `0.1 + 0.2 == 0.3`. It has no largest value. The digits start with the last one. There are no zeros at either end of them, and zero is not negative, so each number has one form. Traits: `Eq`, `Ord`, `Add`, `Sub`, `Mul`, `Neg`, `Display`, `Debug`, `Arguments`, `ToAttribute`, `FromAttribute`, `Encode`, `Decode`, `ToPart`, `FromColumn`.

```ml
/// Why a `Decimal` cannot be written as text.
pub type DecimalError =
  /// The number has more decimal places than were asked for.
  | TooManyPlaces
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// 0
fn zero() -> Decimal

/// A whole number.
fn from(number: i64) -> Decimal

/// Reads a number such as `12`, `-12`, or `12.50`. Nothing else can be in the text, not even
/// spaces, and there are digits on both sides of a `.`.
fn parse(text: local String) -> Decimal does Fail[ParseError]

/// How many digits the number has after the `.`. Zeros at the end do not count: `1.50` has one.
fn decimal_places(value: local Decimal) -> usize

/// The number with exactly `places` digits after the `.`, such as `1.50`.
fn with_places(value: local Decimal, places: usize) -> String does Fail[DecimalError]

/// The nearest number with at most `places` digits after the `.`. In the middle between two, it is
/// the one that is further from 0: `2.345` with two places is `2.35`.
fn rounded(value: local Decimal, places: usize) -> Decimal

/// `value / divisor`, rounded to `places` digits after the `.` as `rounded` does. `None` if
/// `divisor` is 0.
fn divided(value: local Decimal, divisor: local Decimal, places: usize) -> Option[Decimal]
```

## `std/dynamo`
DynamoDB as an effect: items as records, conditions whose names and values never become a part of their text, answers page by page, and transactions.

Works only in native programs (`[PKG-03]`).

- `Expression`, an opaque type. A condition or a change in the language of DynamoDB. `expr` makes one. Names of attributes and values go to the server apart from its text. Traits: `Eq`, `Debug`, `ToAttribute`.

```ml
/// A value of DynamoDB. An item is an `Object`.
pub type Attribute =
  | Null
  | Boolean(Bool)
  /// The digits of a number. DynamoDB keeps 38 of them.
  | Number(String)
  | Text(String)
  | Binary(Array[u8])
  | List(Array[Attribute])
  /// A map from names to values.
  | Object(Array[(String, Attribute)])
  | TextSet(Array[String])
  | NumberSet(Array[String])
  | BinarySet(Array[Array[u8]])
  deriving (Eq, Debug)
// Traits: Eq, Debug, ToAttribute, FromAttribute

/// Types whose values can be kept as attributes. `deriving (ToAttribute)` writes it for a record,
/// which becomes an `Object`, and for a sum type, in the form that `Encode` has.
pub trait ToAttribute {
  /// The attribute that `self` becomes. `Null` in a record means that there is none.
  fn to_attribute(self) -> Attribute

  /// The attribute that an array of the type becomes.
  fn array_to_attribute(items: Array[Self]) -> Attribute {
    List(items.map(fn(item) item.to_attribute()))
  }

  /// What `self` stands for in a `${}` of `expr`: a value.
  fn to_expression(self) -> Expression { Expression { fragments: [Value(self.to_attribute())] } }
}

/// Types whose values can be read from attributes. `deriving (FromAttribute)` writes it for a
/// record and for a sum type. An `opaque` type names a function that checks the value, as in
/// `FromAttribute(parse)`.
pub trait FromAttribute {
  /// Reads a value of this type. A failure has the place in the item, such as `lines[2].price`.
  fn from_attribute(attribute: Attribute) -> Self does Fail[DecodeError]

  /// Reads an array of values of this type.
  fn array_from_attribute(attribute: Attribute) -> Array[Self] does Fail[DecodeError] {
    match attribute {
      List(items) => items.enumerate().map(fn(numbered) {
        inside_element(numbered.0, fn() Self.from_attribute(numbered.1))
      })
      _ => unfit("a list", attribute)
    }
  }

  /// The value of an attribute that is not there, if the type has one, as `Option` does.
  fn missing() -> Option[Self] { None }
}

/// A change of one item, or only a condition on it. `put`, `update`, `delete`, and `check` make
/// one, and nothing happens until it goes to `write` or `transact_write`.
pub type Write = {
  table: String,
  /// The key of the item. The whole item for `Put`.
  item: Attribute,
  action: Action,
  /// What has to be true of the item that is there, or the change does not happen.
  only_if: Option[Expression],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a `Write` does.
pub type Action =
  /// Keeps the item in place of the one with its key.
  | Put
  /// Changes attributes of the item, or makes it.
  | Update(Expression)
  | Delete
  /// Only looks at the condition, in a transaction.
  | Check
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A search in a table or an index. `query` and `scan` make one, `with` changes it, and `page`,
/// `each`, and `all` read it.
pub type Search = {
  table: String,
  /// The name of the index to search in, in place of the table.
  index: Option[String],
  /// The condition on the key. Without one, the whole table is read.
  key: Option[Expression],
  /// What else has to be true. DynamoDB reads the other items too, and only does not send them.
  filter: Option[Expression],
  /// Whether the largest sort key comes first.
  backwards: Bool,
  /// How many items a page looks at. Without a number, it is as many as fit 1 MB.
  limit: Option[i32],
  /// Whether every write that has ended before is seen. It costs twice as much.
  consistent: Bool,
  /// The key after which the search goes on.
  start: Option[Attribute],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The type of an attribute that is a part of a key.
pub type KeyType =
  | TextKey
  | NumberKey
  | BinaryKey
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The attributes of the key of a table or an index. `partition` is what `=` asks for in a query,
/// and `sort` is what the items are in the order of.
pub type KeyShape = { partition: (String, KeyType), sort: Option[(String, KeyType)] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A table for `create_table`, with its indexes by name.
pub type Table = { name: String, key: KeyShape, indexes: Array[(String, KeyShape)] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a program asks DynamoDB for. An own handler of `Dynamo` matches on it.
pub type Request =
  /// The answer has one item or `None` for each key, in their order.
  | Get { table: String, keys: Array[Attribute], consistent: Bool }
  /// Like `Get`, for keys with their tables, and as they all are at one moment.
  | TransactGet(Array[(String, Attribute)])
  | Find(Search)
  /// With `wants_item`, the answer has the item as it is after an update, or as it was before a put
  /// or a delete.
  | Change { write: Write, wants_item: Bool }
  | PutAll { table: String, items: Array[Attribute] }
  | DeleteAll { table: String, keys: Array[Attribute] }
  | TransactWrite(Array[Write])
  /// The answer has an item if the table is new.
  | Create(Table)
  deriving (Eq, Debug)
// Traits: Eq, Debug, HasHeaders

/// What DynamoDB answers: items, and for a search the key after which the next page begins.
pub type Answer = { items: Array[Option[Attribute]], next: Option[Attribute] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why DynamoDB did not do what was asked.
pub type DynamoError =
  /// A condition was not true, so nothing was changed. `write` is the position of its write in the
  /// transaction, and 0 outside of one.
  | ConditionFailed { write: usize }
  /// The table or the account got more requests than it takes, until the time limit ran out.
  | Throttled(String)
  /// Another transaction used an item at the same time, until the time limit ran out.
  | Conflict(String)
  /// There is no such table or index.
  | NoTable(String)
  /// The keys are wrong, or may not do this.
  | NotAllowed(String)
  /// There are no keys or no region.
  | NotSetUp(AwsError)
  /// No answer came. Whether a change happened is not known.
  | NoAnswer(String)
  /// DynamoDB refused the request for another reason, with its name for it.
  | Rejected { code: String, message: String }
  /// An attribute cannot be read as the type of its field, or is not there. `place` is where it is
  /// in the item, such as `lines[2].price`.
  | BadAttribute { place: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// DynamoDB. Its operation waits, so other tasks can run meanwhile. Programs use the functions of
/// this module, which perform it.
pub effect Dynamo {
  fn run(request: Request) -> Answer does Fail[DynamoError]
}

/// One page of a search, and the search for the next one, if there can be more.
pub type Page[T] = { items: Array[T], next: Option[Search] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How to reach DynamoDB.
pub type Options = {
  /// The region of the tables, such as `eu-north-1`.
  region: String,
  keys: Source,
  /// The address, such as `http://127.0.0.1:8000`, if it is not the one of the region.
  endpoint: Option[String],
  /// How long a request can be repeated. An operation with many items sends several.
  limit: Duration,
  /// How long one try of a request can take.
  request_limit: Duration,
}
// Traits: Eq, Debug
```

```ml
/// A record as an attribute. A value that is `Null` is left out, so that the attribute of a
/// `None` is not there.
fn object(fields: Array[(String, Attribute)]) -> Attribute

/// The attribute with this name of an item or another `Object`.
fn field(item: local Attribute, name: local String) -> Option[Attribute]

/// The key of an item with one attribute, as in `key("code", code)`.
fn key[T: ToAttribute](name: String, value: T) -> Attribute

/// The key with one more attribute, for a table with a sort key.
fn and[T: ToAttribute](key: Attribute, name: String, value: T) -> Attribute

/// Makes an expression of a template such as `expr"set visits = visits + ${1}"`. Every word that is
/// not a keyword or a function is the name of an attribute. An expression in a `${}` becomes a
/// piece of the new one.
fn expr(text: Array[String], values: Array[Expression]) -> Expression

/// Makes a piece of an expression of what stands in a `${}` of `expr`.
fn embed[T: ToAttribute](value: T) -> Expression

/// The name of an attribute as a piece of an expression, for one that is only known at run time,
/// is not a word, or is a keyword such as `set`.
fn name(name: String) -> Expression

/// The pieces with `between` between them, as in `join(conditions, expr" and ")`.
fn join(pieces: Array[Expression], between: Expression) -> Expression

/// Fails because an attribute is not what a type needs.
fn unfit[T](wanted: local String, found: local Attribute) -> T does Fail[DecodeError]

/// Reads the attribute `name` of an item, for `deriving (FromAttribute)`.
fn decode_field[T: FromAttribute](
  item: Attribute,
  name: local String,
) -> T does Fail[DecodeError]

/// Reads the name of the variant of a sum type, for `deriving (FromAttribute)`.
fn decode_variant(item: Attribute) -> String does Fail[DecodeError]

/// Reads one of the `count` values of a variant, for `deriving (FromAttribute)`.
fn decode_value[T: FromAttribute](
  item: Attribute,
  position: usize,
  count: usize,
) -> T does Fail[DecodeError]

/// Fails because a sum type has no such variant, for `deriving (FromAttribute)`.
fn unknown_variant[T](name: local String) -> T does Fail[DecodeError]

/// Passes a value to the function that checks it, for `FromAttribute(parse)`.
fn checked[A, T, X: Display](
  value: A,
  check: fn(A) -> T does Fail[X],
) -> T does Fail[DecodeError]

/// Keeps `item` in place of the one that has its key.
fn put[T: ToAttribute](table: String, item: T) -> Write

/// Changes the item with `key`, as in `update("links", key("code", code), expr"add visits ${1}")`.
/// If there is none, it is made.
fn update(table: String, key: Attribute, change: Expression) -> Write

/// Removes the item with `key`, if there is one.
fn delete(table: String, key: Attribute) -> Write

/// Changes nothing, and lets a transaction happen only if `condition` is true of the item with
/// `key`.
fn check(table: String, key: Attribute, condition: Expression) -> Write

/// The write, but only if `condition` is true of the item that is there. Otherwise it fails with
/// `ConditionFailed`. With a condition already, both have to be true.
fn only_if(write: Write, condition: Expression) -> Write

/// The items whose key fits, in the order of the sort key, as in
/// `query("orders", expr"customer = ${customer} and placed > ${day}")`.
fn query(table: String, key: Expression) -> Search

/// All items of a table, in no order.
fn scan(table: String) -> Search

/// An answer with these items, for an own handler of `Dynamo`.
fn found[T: ToAttribute](items: Array[T]) -> Answer

/// An answer without an item, for an own handler of `Dynamo`.
fn nothing() -> Answer

/// Reads an item as a record, as every function here does with what it gets.
fn read[T: FromAttribute](item: Attribute) -> T does Fail[DynamoError]

/// The item with `key`, or `None`. With `consistent`, it is as every write left it that has ended
/// before, which costs twice as much.
fn get[T: FromAttribute](
  table: String,
  key: Attribute,
  consistent: Bool = false,
) -> Option[T] does Dynamo, Fail[DynamoError]

/// The items with these keys, in their order, with `None` for a key without an item. It asks for
/// 100 at once, and again for those that DynamoDB left out.
fn get_all[T: FromAttribute](
  table: String,
  keys: Array[Attribute],
  consistent: Bool = false,
) -> Array[Option[T]] does Dynamo, Fail[DynamoError]

/// Up to 100 items of any tables, as they all are at one moment, in the order of the keys. `read`
/// makes a record of each.
fn transact_get(
  keys: Array[(String, Attribute)],
) -> Array[Option[Attribute]] does Dynamo, Fail[DynamoError]

/// Does what a `Write` says.
fn write(write: Write) -> Unit does Dynamo, Fail[DynamoError]

/// Does what a `Write` says, and gives the item as it is after an update, or as it was before a put
/// or a delete.
fn write_and_get[T: FromAttribute](write: Write) -> Option[T] does Dynamo, Fail[DynamoError]

/// Up to 100 writes that happen together, or not at all. Fails with `ConditionFailed` if the
/// condition of one is not true.
fn transact_write(writes: Array[Write]) -> Unit does Dynamo, Fail[DynamoError]

/// Keeps the items, each in place of the one that has its key. It sends 25 at once, and those again
/// that DynamoDB did not take. After a failure, some of them can be there.
fn put_all[T: ToAttribute](
  table: String,
  items: Array[T],
) -> Unit does Dynamo, Fail[DynamoError]

/// Removes the items with these keys, in the same way as `put_all`.
fn delete_all(table: String, keys: Array[Attribute]) -> Unit does Dynamo, Fail[DynamoError]

/// Reads one page of a search. A page with few items or none can have a next one, because `filter`
/// leaves items out after a page is full.
fn page[T: FromAttribute](search: Search) -> Page[T] does Dynamo, Fail[DynamoError]

/// Runs `visit` with each item of a search. It asks for a page when the one before is done, so only
/// one is in memory.
fn each[T: FromAttribute, E](
  search: Search,
  visit: fn(T) -> Unit does (Dynamo, Fail[DynamoError], E),
) -> Unit does Dynamo, Fail[DynamoError], E

/// All items of a search, from every page.
fn all[T: FromAttribute](search: Search) -> Array[T] does Dynamo, Fail[DynamoError]

/// Makes a table that is paid for by request, waits until it can be used, and gives `true`. Gives
/// `false` if there is one with its name, which stays as it is. It is for tests and for small
/// programs: a service gets its tables from whoever sets it up.
fn create_table(table: Table) -> Bool does Dynamo, Fail[DynamoError]

/// Runs `body` with a DynamoDB that is only a function from a request to its answer, for tests.
fn answered[T, E](
  answer: kept fn(Request) -> Answer does (Fail[DynamoError], E),
  body: fn() -> T does (Dynamo, E),
) -> T does E

/// The options for a region: 15 seconds for an operation, and 5 for a request.
fn options(region: String, keys: Source) -> Options

/// The options that the environment gives: `region_from_env` and `source_from_env` of `std/aws`,
/// and the address in `AWS_ENDPOINT_URL_DYNAMODB` or `AWS_ENDPOINT_URL`, if one is set.
fn options_from_env() -> Options does Env, Fail[DynamoError]

/// Runs `body` with the DynamoDB that `options` say. Nothing is sent before the first operation.
fn connect[T, E](
  options: Options,
  body: fn() -> T does (Dynamo, E),
) -> T does Http, Async, Clock, Random, E
```

## `std/env`
What a program is started with.

Works only in native programs (`[PKG-03]`).

```ml
/// Why a variable of the environment could not be read.
pub type EnvError = | Missing(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Arguments and environment variables.
pub effect Env {
  /// The arguments of the program, without the name of the program itself.
  fn args() -> Array[String]
  /// The value of an environment variable.
  fn var(name: String) -> String does Fail[EnvError]
}
```

## `std/f32`
Functions for `f32`.

```ml
/// Reads a number such as `12`, `-1.5`, or `2.5e-3`. Nothing else can be in the text, not even
/// spaces. The result is the nearest number of the type.
fn parse(text: local String) -> f32 does Fail[ParseError]

/// The square root. A negative number gives `NaN`.
fn sqrt(value: f32) -> f32

/// `value` raised to `power`.
fn pow(value: f32, power: f32) -> f32

/// `value` without its sign.
fn abs(value: f32) -> f32

/// The largest whole number that is not above `value`.
fn floor(value: f32) -> f32

/// The smallest whole number that is not below `value`.
fn ceil(value: f32) -> f32

/// `value` without its fraction.
fn trunc(value: f32) -> f32

/// The nearest whole number to `value`. A half goes away from zero.
fn round(value: f32) -> f32

/// Whether `value` is `NaN`.
fn is_nan(value: f32) -> Bool

/// Whether `value` is finite, which is neither infinite nor `NaN`.
fn is_finite(value: f32) -> Bool

/// The sine of `value`, in radians.
fn sin(value: f32) -> f32

/// The cosine of `value`, in radians.
fn cos(value: f32) -> f32

/// The tangent of `value`, in radians.
fn tan(value: f32) -> f32

/// `e` raised to `value`.
fn exp(value: f32) -> f32

/// The natural logarithm of `value`.
fn ln(value: f32) -> f32

/// The bits of `value` as IEEE 754 has them: the sign, the exponent, and the fraction.
fn to_bits(value: f32) -> u32

/// The number with these bits.
fn from_bits(bits: u32) -> f32

fn to_f64(value: f32) -> f64

fn try_to_i8(value: f32) -> Option[i8]

fn try_to_i16(value: f32) -> Option[i16]

fn try_to_i32(value: f32) -> Option[i32]

fn try_to_i64(value: f32) -> Option[i64]

fn try_to_u8(value: f32) -> Option[u8]

fn try_to_u16(value: f32) -> Option[u16]

fn try_to_u32(value: f32) -> Option[u32]

fn try_to_u64(value: f32) -> Option[u64]

fn try_to_usize(value: f32) -> Option[usize]

/// The larger of `value` and `other`, in the order of `[TYP-47]`: `NaN` is larger than every
/// other number.
fn max(value: f32, other: f32) -> f32

/// The smaller of `value` and `other`, in the order of `[TYP-47]`: `NaN` is larger than every
/// other number.
fn min(value: f32, other: f32) -> f32

/// `value` limited to `low` to `high`, in the order of `[TYP-47]`. Panics if `low` is larger
/// than `high`; `checked_clamp` gives `None` instead.
fn clamp(value: f32, low: f32, high: f32) -> f32

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: f32, low: f32, high: f32) -> Option[f32]
```

## `std/f64`
Functions for `f64`.

```ml
/// Reads a number such as `12`, `-1.5`, or `2.5e-3`. Nothing else can be in the text, not even
/// spaces. The result is the nearest number of the type.
fn parse(text: local String) -> f64 does Fail[ParseError]

/// The square root. A negative number gives `NaN`.
fn sqrt(value: f64) -> f64

/// `value` raised to `power`.
fn pow(value: f64, power: f64) -> f64

/// `value` without its sign.
fn abs(value: f64) -> f64

/// The largest whole number that is not above `value`.
fn floor(value: f64) -> f64

/// The smallest whole number that is not below `value`.
fn ceil(value: f64) -> f64

/// `value` without its fraction.
fn trunc(value: f64) -> f64

/// The nearest whole number to `value`. A half goes away from zero.
fn round(value: f64) -> f64

/// Whether `value` is `NaN`.
fn is_nan(value: f64) -> Bool

/// Whether `value` is finite, which is neither infinite nor `NaN`.
fn is_finite(value: f64) -> Bool

/// The sine of `value`, in radians.
fn sin(value: f64) -> f64

/// The cosine of `value`, in radians.
fn cos(value: f64) -> f64

/// The tangent of `value`, in radians.
fn tan(value: f64) -> f64

/// `e` raised to `value`.
fn exp(value: f64) -> f64

/// The natural logarithm of `value`.
fn ln(value: f64) -> f64

/// The bits of `value` as IEEE 754 has them: the sign, the exponent, and the fraction.
fn to_bits(value: f64) -> u64

/// The number with these bits.
fn from_bits(bits: u64) -> f64

/// The nearest `f32`. A number beyond the largest `f32` becomes infinity, and `NaN` stays `NaN`.
fn round_to_f32(value: f64) -> f32

fn try_to_i8(value: f64) -> Option[i8]

fn try_to_i16(value: f64) -> Option[i16]

fn try_to_i32(value: f64) -> Option[i32]

fn try_to_i64(value: f64) -> Option[i64]

fn try_to_u8(value: f64) -> Option[u8]

fn try_to_u16(value: f64) -> Option[u16]

fn try_to_u32(value: f64) -> Option[u32]

fn try_to_u64(value: f64) -> Option[u64]

fn try_to_usize(value: f64) -> Option[usize]

/// The larger of `value` and `other`, in the order of `[TYP-47]`: `NaN` is larger than every
/// other number.
fn max(value: f64, other: f64) -> f64

/// The smaller of `value` and `other`, in the order of `[TYP-47]`: `NaN` is larger than every
/// other number.
fn min(value: f64, other: f64) -> f64

/// `value` limited to `low` to `high`, in the order of `[TYP-47]`. Panics if `low` is larger
/// than `high`; `checked_clamp` gives `None` instead.
fn clamp(value: f64, low: f64, high: f64) -> f64

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: f64, low: f64, high: f64) -> Option[f64]
```

## `std/files`
Files and folders, and the files of a page.

Works only in native programs (`[PKG-03]`).

- `File`, an opaque type. A file that is open. `Files.close` ends its use. Traits: `Debug`.

```ml
/// What a file is opened for.
pub type Mode =
  /// Reads a file that exists.
  | Read
  /// Creates the file, or empties it.
  | Write
  /// Creates the file if needed, and writes everything at its end.
  | Append
  /// Creates the file, and fails with `Exists` if it is there.
  | CreateNew
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What is known about a file or folder.
pub type Info = {
  size: u64,
  changed: Time,
  is_folder: Bool,
  is_file: Bool,
  is_link: Bool,
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why something could not be done with a file or folder.
pub type FileError = { path: String, problem: FileProblem }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// The kind of problem that a file or folder operation can have.
pub type FileProblem =
  /// There is no file or folder at the path.
  | NotFound
  /// The program may not use the path in this way.
  | NotAllowed
  /// The path is a folder, where a file was needed.
  | IsFolder
  /// Something is already at the path.
  | Exists
  /// The content is not UTF-8.
  | NotText
  /// Another problem, with the message of the system.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The file system. A path is text with `/` between folders. If it does not start at the root, it
/// starts at the folder that the program was started in.
pub effect Files {
  /// Opens a file.
  fn open(path: String, mode: Mode) -> File does Fail[FileError]
  /// The next bytes, at most `count`, and at least one unless the file has ended. At the end, the
  /// array is empty.
  fn read(file: local File, count: usize) -> Array[u8] does Fail[FileError]
  /// The next line without its line end, and `None` at the end. Fails with `NotText` if the line
  /// is not UTF-8.
  fn read_line(file: local File) -> Option[String] does Fail[FileError]
  /// Writes all bytes.
  fn write(file: local File, bytes: Array[u8]) -> Unit does Fail[FileError]
  /// Sets the place of the next `read` or `write`, counted in bytes from the start of the file.
  fn seek(file: local File, position: u64) -> Unit does Fail[FileError]
  /// Ends the use of the file. Using it afterwards, or closing it twice, is a panic.
  fn close(file: File) -> Unit
  /// Describes a file or folder.
  fn info(path: String) -> Info does Fail[FileError]
  /// The names in a folder, without the path, in the order of `Ord` for `String`.
  fn list(path: String) -> Array[String] does Fail[FileError]
  /// Creates a folder, and the folders above it that are missing. Does nothing if it exists.
  fn create_folder(path: String) -> Unit does Fail[FileError]
  /// Gives a file or folder a new path, and replaces a file that has this path.
  fn rename(from: String, to: String) -> Unit does Fail[FileError]
  /// Deletes a file, or a folder that is empty.
  fn remove(path: String) -> Unit does Fail[FileError]
}

/// What is directly in a folder.
pub type Entry = { path: String, kind: Kind }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What an `Entry` is.
pub type Kind =
  /// A file with content.
  | PlainFile
  | Folder
  /// A link to something else, whatever that is.
  | Link
  /// Something that is neither, such as a socket or a device.
  | Special
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What programs that look after files and folders need besides `Files`. It is an effect of its own,
/// so that a handler of `Files` in a test needs no clauses for it.
pub effect FileSystem {
  /// What is directly in a folder, in the order of `Ord` for `String`. Each path has the path of
  /// the folder before its name.
  fn entries(path: String) -> Array[Entry] does Fail[FileError]
  /// Who may do what with a file or folder, as Unix has it: `0o600` if only its user reads and
  /// writes it.
  fn permissions(path: String) -> u32 does Fail[FileError]
  /// Changes who may do what with a file or folder: `0o644` lets everybody read a file, and `0o755`
  /// lets everybody run a program or open a folder. Fails for more than `0o777`.
  fn set_permissions(path: String, permissions: u32) -> Unit does Fail[FileError]
  /// Makes an empty folder that only the user can open, in the folder of the system for temporary
  /// files, and gives its path. Nothing removes it: `with_temporary_folder` does.
  fn create_temporary_folder() -> String does Fail[FileError]
}
```

```ml
/// The file with a number. An own handler of `Files` makes its files with it.
fn file(number: i32) -> File

/// The number of a file, which the handler of `Files` gave it.
fn number(file: local File) -> i32

/// Opens a file, runs `body` with it, and closes it however `body` ends. The file cannot be kept.
fn opened[T, E](
  path: String,
  mode: Mode,
  body: fn(local File) -> T does (Files, E),
) -> T does Files, Fail[FileError], E

/// The whole content of a file.
fn read_bytes(path: String) -> Array[u8] does Files, Fail[FileError]

/// The whole content of a file. Fails with `NotText` if it is not UTF-8.
fn read_text(path: String) -> String does Files, Fail[FileError]

/// Writes text to a file as UTF-8.
fn write_text(file: local File, text: local String) -> Unit does Files, Fail[FileError]

/// Replaces the whole file at `path` with text in UTF-8, or creates it. A crash or a failure leaves
/// the whole old file or the whole new one: see `save_bytes`.
fn save_text(path: String, text: local String) -> Unit does Files, Fail[FileError]

/// Replaces the whole file at `path` with bytes, or creates it. The bytes are written to a new file
/// whose path ends in `.tmp`, which is then renamed to `path`, so that a crash or a failure leaves
/// the whole old file or the whole new one. If writing or renaming fails, the new file is removed;
/// a failed renaming names `path`.
/// Two tasks should not save to the same path at the same time, because both write the same new
/// file.
fn save_bytes(path: String, bytes: Array[u8]) -> Unit does Files, Fail[FileError]

/// Writes text in UTF-8 at the end of the file at `path`, and creates the file if needed.
fn append_text(path: String, text: local String) -> Unit does Files, Fail[FileError]

/// Copies the content of the file at `from` to `to`, and replaces a file there. As with
/// `save_bytes`, a crash or a failure leaves the whole old file or the whole new one, and copying a
/// file to itself changes nothing. The copy is a new file, which only its user can read.
fn copy(from: String, to: String) -> Unit does Files, Fail[FileError]

/// Everything below a folder, a folder before what is in it, and otherwise in the order of `entries`.
/// Links are in it and are not followed, so a circle of links is no problem.
fn walk(path: String) -> Array[Entry] does FileSystem, Fail[FileError]

/// Removes a file, or a folder with everything in it. A link is removed, and what it points to
/// stays. Does nothing if there is nothing at `path`.
fn remove_all(path: String) -> Unit does Files, FileSystem, Fail[FileError]

/// Runs `body` with the path of a new empty folder that only the user can open, and removes the
/// folder with everything in it however `body` ends.
fn with_temporary_folder[T, E](
  body: fn(String) -> T does (Files, FileSystem, E),
) -> T does Files, FileSystem, Fail[FileError], E

/// Runs `body` with the path of a new empty file that only the user can open, and removes the file
/// however `body` ends.
fn with_temporary_file[T, E](
  body: fn(String) -> T does (Files, FileSystem, E),
) -> T does Files, FileSystem, Fail[FileError], E

/// The type of a file with this name, from its extension, such as `text/html; charset=utf-8` for
/// `index.html`. Names with another extension get `application/octet-stream`.
fn media_type(name: String) -> String

/// The path inside a folder that `path` names, without its first `/`, with each segment's `%`
/// codes read, or `None` if it is outside the folder, has an empty segment, or has one that starts
/// with a dot. `/` is `index.html`.
fn file_path(path: String) -> Option[String]

/// Answers `request` with the file of the page in `folder` that it asks for. It answers `Get` and `Head`:
/// `/` is `index.html`, the type of the file comes from its extension, the answer has an `etag`
/// and `cache-control: no-cache`, and a request with `if-none-match` that names the tag gets 304.
/// A path that leaves the folder, names a part that starts with a dot or contains a link, or is
/// not a file gets 404. Other methods get 405. A file of more than 64 KiB is read in parts.
fn page(folder: String, request: Request) -> Response does Files, HttpParts, Fail[HttpError]
```

## `std/foreign`
Code that is not written in Asterion.

Works only in the browser (`[PKG-03]`).

```ml
/// Marks functions that call foreign code. It has no operations, so a test cannot replace it.
pub effect IO {}
```

## `std/format`
Patterns for the text of dates and times, which write it and read it.  A pattern is a text with parts: `pattern"${Day} ${MonthName} ${Year}"` writes `05 July 2026`. The parts are variants of `DatePart`, so the compiler finds one that does not exist.

- `Pattern`, an opaque type. How the text of a date or a time looks. `pattern` makes one. Traits: `Eq`, `Debug`.

```ml
/// A piece of a date or a time in a pattern.
pub type DatePart =
  /// Four digits, such as `2026`, or a sign and at least six.
  | Year
  /// `07`
  | Month
  /// `7`
  | MonthNumber
  /// `July`
  | MonthName
  /// `Jul`
  | MonthShort
  /// `05`
  | Day
  /// `5`
  | DayNumber
  /// `Sunday`
  | WeekdayName
  /// `Sun`
  | WeekdayShort
  /// The week of ISO 8601, `27`.
  | Week
  /// The year that the week belongs to, `2026`.
  | WeekYear
  /// From `00` to `23`.
  | Hour
  /// From `0` to `23`.
  | HourNumber
  /// From `1` to `12`, which needs `AmPm` as well.
  | Hour12
  /// `AM` or `PM`
  | AmPm
  | Minute
  | Second
  /// Three digits.
  | Millis
  /// How far the clocks are ahead of UTC, such as `+01:00`, or `Z` if they are not.
  | Offset
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Makes a pattern, as in `pattern"${Year}-${Month}-${Day}"`.
fn pattern(fragments: Array[String], parts: Array[DatePart]) -> Pattern

/// RFC 3339 with seconds, such as `2026-12-22T09:30:00+01:00`. `Time.parse` reads it as well, also
/// with digits after the seconds.
fn rfc3339() -> Pattern

/// The form of dates in the headers of HTTP, such as `Tue, 22 Dec 2026 08:30:00 GMT`. It is for the
/// zone `zone.utc()`, whose time is GMT.
fn http() -> Pattern

/// The text of a moment, as the calendars and clocks of a zone show it.
fn format(pattern: local Pattern, time: local Time, zone: local Zone) -> String

/// The text of a date. Panics if the pattern has a part for the time of day or the offset, which a
/// date does not have.
fn format_date(pattern: local Pattern, date: Date) -> String

/// The text of a date and a time of day. Panics if the pattern has the offset, which they do not
/// have without a zone.
fn format_date_time(pattern: local Pattern, shown: local DateTime) -> String

/// Reads the text of a moment. Without `Offset` in the pattern, the text is about the clocks of
/// `zone`, as for `zone.time`. Parts of the time of day that the pattern does not have are 0.
/// Panics if the pattern has no year, month, or day, as the functions below do.
fn parse(pattern: local Pattern, text: String, zone: local Zone) -> Time does Fail[DateError]

/// Reads the text of a date. Parts of the time of day are read and left out.
fn parse_date(pattern: local Pattern, text: String) -> Date does Fail[DateError]

/// Reads the text of a date and a time of day. The offset is read and left out.
fn parse_date_time(pattern: local Pattern, text: String) -> DateTime does Fail[DateError]
```

## `std/grpc`
Calls of gRPC, which programs in all languages speak: a service is an effect that `asterion proto` makes from a `.proto` file, the caller performs it, and a server handles it.

Works only in native programs (`[PKG-03]`).

- `Server`, an opaque type. A server that listens.
- `Arrived`, an opaque type. A call that came to a server.
- `Over`, an opaque type. Says when the calls that send streams are over, because the code that makes them has ended.
- `Answered`, an opaque type. How the server ended a call, which goes through the handler of a service.
- `Call`, an opaque type. A call for the code that `asterion proto` writes.
- `Service[E]`, an opaque type. A service for `serve`. The function of each service that `asterion proto` makes gives one.

```ml
/// Why a call failed, as all programs with gRPC say it.
pub type Code = statuses.Code
// Traits: Eq, Display, Debug

/// How a call failed.
pub type Status = statuses.Status
// Traits: Eq, Display, Debug

/// Messages of a type that come one after the other.
pub type Stream[T] = streams.Stream[T]
// Traits: Debug

/// What came for a call of `ask_with_headers`: the `answer`, and what the server said besides it,
/// `headers` before it and `trailers` after it.
pub type Replied[A] = open.Replied[A]
// Traits: Eq, Debug

/// Connections of gRPC: those of the caller, and servers. The operations are for the functions of
/// this module, and for functions that go around calls, as `with_headers` does.
pub effect Grpc {
  /// Starts to take calls at `address`, such as `0.0.0.0:50051`. Port 0 lets the system choose.
  fn listen(address: String, settings: Settings) -> Server does Fail[Status]
  /// Waits for the next call.
  fn next(server: local Server) -> Arrived does Fail[Status]
  /// Ends the use of a server, and the calls on it.
  fn stop(server: Server) -> Unit
  /// Begins a call, on a connection that is kept for the calls after it.
  fn open(call: Outgoing) -> Link does Fail[Status]
}

/// How a call begins.
pub type Outgoing = {
  url: String,
  keys: Option[TlsKeys],
  /// The service and the method, such as `/shop.v1.Orders/Place`.
  method: String,
  headers: Array[Header],
  /// How many milliseconds the call may take. The `async.timeout` around a call holds as well.
  limit: Option[i64],
  /// The most bytes of a message that is taken.
  most: usize,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Where a service is, and how it is asked. `target(url)` gives the usual settings, to change with
/// `with`.
pub type Target = {
  /// `https://` for TLS, or `http://` without it, with a host and a port.
  url: String,
  /// What every call tells the server besides its request, such as who calls.
  headers: Array[Header],
  /// How long a call may take whose answer is one message. For others, use `async.timeout`.
  limit: Option[Duration],
  /// The certificate that the client presents to a server that asks for one.
  keys: Option[TlsKeys],
  /// The most bytes of a message that is taken.
  most: usize,
  /// Whether large messages are made smaller with gzip.
  compresses: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// How a server works. `settings()` gives the usual ones, to change with `with`.
pub type Settings = {
  /// How many connections the server has open at once. More wait until one closes.
  connections: usize,
  /// How many calls are open at once. More fail with `Unavailable`.
  calls: usize,
  /// The most bytes of a message that is taken.
  most: usize,
  /// What a server needs to speak TLS.
  tls: Option[Tls],
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What the code of a service knows of the call that it answers.
pub effect Caller {
  /// The service and the method, such as `/shop.v1.Orders/Place`.
  fn method() -> String
  /// What the caller said besides the request.
  fn headers() -> Array[Header]
  /// The address of the caller.
  fn address() -> String
  /// The name in the certificate that the caller presented, if the server asks for one.
  fn name() -> Option[String]
  /// Says something before the answer. It goes out at once, and only the first time counts.
  fn send_headers(headers: Array[Header]) -> Unit
  /// Says something after the answer.
  fn add_trailers(trailers: Array[Header]) -> Unit
}
```

```ml
/// The failure of a call, as in `Fail.raise(grpc.status(NotFound, "there is no order 7"))`.
fn status(code: Code, message: String) -> Status

/// A stream of what `body` sends with `out.send(message)`, which runs as a task of the scope. The
/// stream ends when `body` ends, and fails when `body` fails.
fn stream[T, E](
  scope: local Scope[E],
  body: kept fn(streams.Out[T]) -> Unit does (Async, Fail[Status], E),
) -> Stream[T] does Async

/// A stream of these messages.
fn stream_of[T, E](scope: local Scope[E], items: Array[T]) -> Stream[T] does Async

/// A stream of what comes through a channel, such as that of a task that subscribed to a
/// `Publisher`. It ends when the channel is closed, and closes the channel when it is ended early.
fn from_channel[T](channel: Channel[T]) -> Stream[T]

/// The address that a server listens at, with the port that the system chose.
fn address(server: local Server) -> String

/// The service at a URL such as `https://orders.example.com:443`, with 30 seconds for each answer
/// and messages of at most 4 MiB. Without TLS, the URL starts with `http://`.
fn target(url: String) -> Target

/// Calls a method with one message for one message. `asterion proto` writes the calls of this and
/// of the next functions.
fn ask[Q: Message, A: Message](
  target: Target,
  method: String,
  request: Q,
) -> A does Grpc, Async, Fail[Status]

/// The same as `ask`, with what the server said besides the answer.
fn ask_with_headers[Q: Message, A: Message](
  target: Target,
  method: String,
  request: Q,
) -> Replied[A] does Grpc, Async, Fail[Status]

/// Calls a method with one message for a stream.
fn ask_for_many[Q: Message, A: Message](
  target: Target,
  method: String,
  request: Q,
) -> Stream[A] does Grpc, Async, Fail[Status]

/// Runs `body` with a scope for the tasks that send the streams of its calls. When `body` ends, they
/// stop.
fn sending[T, E](body: fn(local Scope[E], Over) -> T does (Async, E)) -> T does Async, E

/// Calls a method with a stream for one message.
fn send_many[Q: Message, A: Message, E](
  scope: local Scope[E],
  over: Over,
  target: Target,
  method: String,
  requests: Stream[Q],
) -> A does Grpc, Async, Fail[Status]

/// Calls a method with a stream for a stream.
fn exchange_many[Q: Message, A: Message, E](
  scope: local Scope[E],
  over: Over,
  target: Target,
  method: String,
  requests: Stream[Q],
) -> Stream[A] does Grpc, Async, Fail[Status]

/// Runs `body`, and gives each of its calls these headers as well, such as the ID of the request
/// that they are for. It goes around the functions that end in `_at`.
fn with_headers[T, E](
  headers: Array[Header],
  body: fn() -> T does (Grpc, E),
) -> T does Grpc, E

/// Runs `body` for at most this long. A call that is open then is broken off, and fails with
/// `DeadlineExceeded`. The server hears how much time there is.
fn within[T, E](
  limit: Duration,
  body: fn() -> T does (Async, Fail[Status], E),
) -> T does Async, Fail[Status], E

/// The usual settings: 10000 connections, 10000 calls, messages of at most 4 MiB, and no TLS.
fn settings() -> Settings

/// The value of the first header of the caller with this name, without regard to case.
fn header(name: local String) -> Option[String] does Caller

/// Runs the code of a service in a test, as if a caller said these headers.
fn called_with[T, E](headers: Array[Header], body: fn() -> T does (Caller, E)) -> T does E

/// Why the call failed, or `None` if it did not.
fn failure(answered: local Answered) -> Option[Status]

/// The name of the method, such as `Place`.
fn method(call: local Call) -> String

/// Makes a service from its whole name, its file, and the function that answers a call.
fn service[E](
  name: String,
  file: File,
  answer: kept fn(Call) -> Answered does (Caller, Async, E),
) -> Service[E]

/// The same service under another whole name, for clients that know it by an older one.
fn renamed[E](service: Service[E], name: String) -> Service[E]

/// The whole name of a service, such as `shop.v1.Orders`.
fn service_name[E](service: local Service[E]) -> String

/// The `.proto` file of a service.
fn service_file[E](service: local Service[E]) -> File

/// Answers a call with one message for one message. `asterion proto` writes the calls of this and
/// of the next functions.
fn answer[Q: Message, A: Message, E](
  call: Call,
  code: fn(Q) -> A does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call with one message with a stream.
fn answer_with_many[Q: Message, A: Message, E](
  call: Call,
  code: fn(Q) -> Stream[A] does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call with a stream with one message.
fn answer_many[Q: Message, A: Message, E](
  call: Call,
  code: fn(Stream[Q]) -> A does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call with a stream with a stream.
fn answer_many_with_many[Q: Message, A: Message, E](
  call: Call,
  code: fn(Stream[Q]) -> Stream[A] does (Fail[Status], E),
) -> Answered does Async, E

/// Answers a call of a method that the service does not have.
fn answer_unknown(call: Call) -> Answered does Async

/// Takes the calls at `address`, such as `0.0.0.0:50051`, with the usual settings, and answers each
/// with one of the services in a task of its own.
fn serve[E](
  address: String,
  services: Array[Service[E]],
) -> Unit does Grpc, Async, Fail[Status], E

/// The same with settings.
fn serve_with[E](
  address: String,
  settings: Settings,
  services: Array[Service[E]],
) -> Unit does Grpc, Async, Fail[Status], E

/// Answers the calls of a server that listens already, until that is cancelled.
fn answer_calls[E](
  server: local Server,
  settings: Settings,
  services: Array[Service[E]],
) -> Unit does Grpc, Async, Fail[Status], E
```

## `std/grpc/details`
What programs can read about a call of gRPC that failed, as messages that all languages have: `status.with_detail(...)` adds one, and `status.detail()` finds it. `cargo xtask codegen` makes its first part from the `.proto` files in `compiler/crates/asterion-proto/protos/`.

```ml
/// Why a call failed, as `std/grpc` sends it when it has details.
pub type Status = {
  /// The number of a `Code` of `std/grpc`.
  code: i32,
  message: String,
  /// What programs can read about it, such as `BadRequest`.
  details: Array[known.Any],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Why a call failed, for programs.
pub type ErrorInfo = {
  /// A name such as `CARD_EXPIRED`, which stays the same.
  reason: String,
  /// Who gives the reason its meaning, such as `payments.example.com`.
  domain: String,
  /// More about it, by name.
  metadata: Map[String, String],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// When the caller can try again.
pub type RetryInfo = {
  /// How long it should wait at least.
  retry_delay: Option[known.Duration],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Where the failure happened, for those who work on the server.
pub type DebugInfo = {
  stack_entries: Array[String],
  detail: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Which limits the caller went over.
pub type QuotaFailure = {
  violations: Array[QuotaFailureViolation],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

pub type QuotaFailureViolation = {
  subject: String,
  description: String,
  api_service: String,
  quota_metric: String,
  quota_id: String,
  quota_dimensions: Map[String, String],
  quota_value: i64,
  future_quota_value: Option[i64],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What has to be true before the call can work.
pub type PreconditionFailure = {
  violations: Array[PreconditionFailureViolation],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

pub type PreconditionFailureViolation = {
  type_: String,
  subject: String,
  description: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Which fields of the request are wrong.
pub type BadRequest = {
  field_violations: Array[BadRequestFieldViolation],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

pub type BadRequestFieldViolation = {
  /// The path of the field, such as `items[3].price`.
  field: String,
  description: String,
  reason: String,
  localized_message: Option[LocalizedMessage],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What finds the request in the logs of the server.
pub type RequestInfo = {
  request_id: String,
  serving_data: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The thing that the call is about, as one that does not exist.
pub type ResourceInfo = {
  resource_type: String,
  resource_name: String,
  owner: String,
  description: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Where one can read more.
pub type Help = {
  links: Array[HelpLink],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

pub type HelpLink = {
  description: String,
  url: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A text for the person who uses the program.
pub type LocalizedMessage = {
  /// The language of the text, such as `sv-SE`.
  locale: String,
  message: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

## `std/grpc/health`
Says whether the services of a server work, to whoever starts it or sends calls to it, such as Kubernetes. `added` does it with one line. `cargo xtask codegen` makes its first part from the `.proto` files in `compiler/crates/asterion-proto/protos/`.

Works only in native programs (`[PKG-03]`).

```ml
/// Asks about a service.
pub type HealthCheckRequest = {
  /// The whole name of the service, or nothing for the server as a whole.
  service: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Whether a service works.
pub type HealthCheckResponse = {
  status: HealthCheckResponseServingStatus,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Asks about all services.
pub type HealthListRequest = {
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Whether each service works, by its name.
pub type HealthListResponse = {
  statuses: Map[String, HealthCheckResponse],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Whether a service works.
pub type HealthCheckResponseServingStatus =
  | Unknown
  | Serving
  | NotServing
  /// Only `watch` says this. `check` fails with `NotFound`.
  | ServiceUnknown
  /// A number that this program does not know.
  | Other(i32)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Says whether the services of a server work.
pub effect Health {
  /// Whether a service works now.
  fn check(request: HealthCheckRequest) -> HealthCheckResponse does Fail[grpc.Status]
  /// All services that the server knows about.
  fn list(request: HealthListRequest) -> HealthListResponse does Fail[grpc.Status]
  /// The same, and then each change.
  fn watch(request: HealthCheckRequest) -> grpc.Stream[HealthCheckResponse] does Fail[grpc.Status]
}
```

```ml
/// Runs `body` with each operation of `Health` sent to the server at `target`.
fn health_at[T, E](
  target: grpc.Target,
  body: fn() -> T does (Health, E),
) -> T does grpc.Grpc, Async, E

/// The service `Health` for `grpc.serve`. `code` is the handler of `Health` that answers, and
/// is around each call.
fn health_service[E](
  code: kept fn(fn() -> grpc.Answered does (Health, Async)) -> grpc.Answered does (
    grpc.Caller,
    Async,
    E,
  ),
) -> grpc.Service[E]

/// The services with one more, which says that each of them works as long as the server runs.
fn added[E](services: Array[grpc.Service[E]]) -> Array[grpc.Service[E]]

/// The services with one more, which says whether each of them works as `is_well` says for its whole
/// name. The name of the server as a whole is empty.
fn added_with[E](
  services: Array[grpc.Service[E]],
  is_well: kept fn(String) -> Bool does (Async, E),
) -> Array[grpc.Service[E]]
```

## `std/grpc/link`
The messages of a call of gRPC that is open. Programs use `std/grpc` instead.

Works only in native programs (`[PKG-03]`).

- `Link`, an opaque type. A call that is open, on either side. Traits: `Eq`, `Debug`.

```ml
/// What came for a call of `ask_with_headers`.
pub type Replied[A] = {
  answer: A,
  /// What the server said besides the answer: before it, and after it.
  headers: Array[Header],
  trailers: Array[Header],
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Sends a message. False if the other side takes no more.
fn sent[T: Message](link: local Link, message: T, is_small: Bool) -> Bool does Async

/// The only message on a call.
fn only[T: Message](link: local Link, most: usize) -> T does Async, Fail[Status]

/// The messages on a call.
fn stream_on[T: Message](link: Link, most: usize) -> Stream[T]

/// The only message of an answer, with what is around it.
fn replied[A: Message](link: local Link, most: usize) -> Replied[A] does Async, Fail[Status]

/// Says that no more messages of a request come.
fn done(link: local Link) -> Unit does Async

/// Ends the use of a call. One that is not over is broken off, so that the other side stops.
fn stop(link: local Link) -> Unit

/// Sends the first headers of an answer.
fn start(link: local Link, headers: Array[Header]) -> Unit does Async

/// Adds headers to the end of an answer.
fn trail(link: local Link, trailers: Array[Header]) -> Unit

/// Ends an answer with its status, or as one that worked.
fn end(link: local Link, status: Option[Status]) -> Unit does Async

/// Waits until an answer is over, and says whether the caller left before.
fn left(link: local Link) -> Bool does Async
```

## `std/grpc/reflection`
Tells tools such as `grpcurl` which services a server has, and what their messages are. `added` does it with one line. `cargo xtask codegen` makes its first part from the `.proto` files in `compiler/crates/asterion-proto/protos/`.

Works only in native programs (`[PKG-03]`).

```ml
/// A question about the services of a server.
pub type ServerReflectionRequest = {
  host: String,
  message_request: Option[ServerReflectionRequestMessageRequest],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What `message_request` of `ServerReflectionRequest` can be.
pub type ServerReflectionRequestMessageRequest =
  | FileByFilename(String)
  | FileContainingSymbol(String)
  | FileContainingExtension(ExtensionRequest)
  | AllExtensionNumbersOfType(String)
  | ListServices(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Asks for a field that a file adds to a message of another one.
pub type ExtensionRequest = {
  containing_type: String,
  extension_number: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The answer to a question.
pub type ServerReflectionResponse = {
  valid_host: String,
  original_request: Option[ServerReflectionRequest],
  message_response: Option[ServerReflectionResponseMessageResponse],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What `message_response` of `ServerReflectionResponse` can be.
pub type ServerReflectionResponseMessageResponse =
  | FileDescriptorResponse(FileDescriptorResponse)
  | AllExtensionNumbersResponse(ExtensionNumberResponse)
  | ListServicesResponse(ListServiceResponse)
  | ErrorResponse(ErrorResponse)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Descriptions of files, each a `FileDescriptorProto`.
pub type FileDescriptorResponse = {
  file_descriptor_proto: Array[Array[u8]],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The numbers of the fields that others add to a message.
pub type ExtensionNumberResponse = {
  base_type_name: String,
  extension_number: Array[i32],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The services of the server.
pub type ListServiceResponse = {
  service: Array[ServiceResponse],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A service of the server.
pub type ServiceResponse = {
  name: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a question has no answer.
pub type ErrorResponse = {
  error_code: i32,
  error_message: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Says which services a server has and what their messages are, for tools such as `grpcurl`.
pub effect ServerReflection {
  fn server_reflection_info(
    requests: grpc.Stream[ServerReflectionRequest],
  ) -> grpc.Stream[ServerReflectionResponse] does Fail[grpc.Status]
}
```

```ml
/// Runs `body` with each operation of `ServerReflection` sent to the server at `target`.
fn server_reflection_at[T, E](
  target: grpc.Target,
  body: fn() -> T does (ServerReflection, E),
) -> T does grpc.Grpc, Async, E

/// The service `ServerReflection` for `grpc.serve`. `code` is the handler of `ServerReflection` that answers, and
/// is around each call.
fn server_reflection_service[E](
  code: kept fn(fn() -> grpc.Answered does (ServerReflection, Async)) -> grpc.Answered does (
    grpc.Caller,
    Async,
    E,
  ),
) -> grpc.Service[E]

/// The services with one more, which tells tools about all of them. Everyone who can call the server
/// can then read what its `.proto` files say.
fn added[E](services: Array[grpc.Service[E]]) -> Array[grpc.Service[E]]
```

## `std/grpc/status`
How a call of gRPC fails. Programs use `std/grpc`, which has these types too.

```ml
/// Why a call failed, as all programs with gRPC say it.
pub type Code =
  /// Who asked does not want the answer any more.
  | Cancelled
  /// Nothing more is known, as when a server does not say.
  | Unknown
  /// The request is wrong, whatever the server has.
  | InvalidArgument
  /// The time for the call was up before the answer.
  | DeadlineExceeded
  | NotFound
  | AlreadyExists
  /// The caller may not do this. Without a caller that is known, it is `Unauthenticated`.
  | PermissionDenied
  /// A limit was reached, or the server has no more room.
  | ResourceExhausted
  /// What the server has is not in the state for this, as a folder that is not empty.
  | FailedPrecondition
  /// Another call came in between. Trying all of it again can work.
  | Aborted
  /// The request goes past the end of something.
  | OutOfRange
  /// The server does not have this method.
  | Unimplemented
  /// Something broke that should not.
  | Internal
  /// The server cannot be reached, or does not take calls now. Trying again can work.
  | Unavailable
  /// Something was lost for good.
  | DataLoss
  /// It is not known who calls.
  | Unauthenticated
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// How a call failed.
pub type Status = {
  code: Code,
  /// Why, for people who work with the programs. It can be shown to everyone who calls.
  message: String,
  /// Why, for programs: messages such as those of `std/grpc/details`.
  details: Array[Any],
  /// More that the server sent at the end, as names and values.
  trailers: Array[Header],
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The number of a code. A call that worked has the number 0, which is no code.
fn number(code: Code) -> u32

/// The code with a number. One that is not known is `Unknown`.
fn code_of(number: u32) -> Code

/// The failure of a call, as in `Fail.raise(grpc.status(NotFound, "there is no order 7"))`.
fn status(code: Code, message: String) -> Status

/// The status with one more detail for programs, such as a `RetryInfo` or a `BadRequest` of
/// `std/grpc/details`, or a message of your own.
fn with_detail[T: Message](status: Status, detail: T) -> Status

/// The first detail of a type, as in `let retry: Option[RetryInfo] = status.detail()`.
fn detail[T: Message](status: Status) -> Option[T]

/// Whether the same call can work a moment later, as `resilience.retry` asks.
fn is_transient(status: Status) -> Bool

/// The status in the end of a call, which is not 0.
fn received(number: u32, message: String, trailers: Array[Header]) -> Status

/// The bytes in the value of a header whose name ends in `-bin`.
fn binary(value: String) -> Option[Array[u8]]

/// The headers at the end of a call that failed.
fn sent(status: Status) -> Array[Header]
```

## `std/grpc/stream`
Messages that come one after the other, as calls of gRPC send and give them. Programs use `std/grpc`, which has these types and functions too.

- `Stream[T]`, an opaque type. Messages of a type that come one after the other. Traits: `Debug`.
- `Out[T]`, an opaque type. Where the code of `grpc.stream` puts its messages.

```ml
/// A stream from the function that gives the next message and the one that ends it early.
fn pulled[T](
  pull: kept fn() -> Option[T] does (Async, Fail[Status]),
  stop: kept fn() -> Unit does Async,
) -> Stream[T]

/// The next message, after waiting for it, or `None` at the end. Fails as the call that gives the
/// messages does.
fn next[T](stream: Stream[T]) -> Option[T] does Async, Fail[Status]

/// Ends the use of a stream before its end, so that whoever sends the messages stops. Ending it
/// twice does nothing.
fn close[T](stream: Stream[T]) -> Unit does Async

/// Calls `use_one` with each message, and ends the stream if that fails.
fn each[T, E](
  stream: Stream[T],
  use_one: fn(T) -> Unit does (Async, Fail[Status], E),
) -> Unit does Async, Fail[Status], E

/// All messages. A stream with more than `most` of them fails with `ResourceExhausted`, so that it
/// cannot fill the memory.
fn all[T](stream: Stream[T], most: usize = 10000) -> Array[T] does Async, Fail[Status]

/// Sends a message once there is room for it. Fails with `Cancelled` when nobody wants the messages
/// any more, which ends the code that sends them.
fn send[T](out: Out[T], item: T) -> Unit does Async, Fail[Status]

/// A stream of what `body` sends, which runs as a task of the scope. The stream ends when `body`
/// ends, and fails when `body` fails.
fn stream[T, E](
  scope: local Scope[E],
  body: kept fn(Out[T]) -> Unit does (Async, Fail[Status], E),
) -> Stream[T] does Async

/// A stream of these messages.
fn stream_of[T, E](scope: local Scope[E], items: Array[T]) -> Stream[T] does Async

/// A stream of what comes through a channel, such as that of a task that subscribed to a
/// `Publisher`. It ends when the channel is closed, and closes the channel when it is ended early.
fn from_channel[T](channel: Channel[T]) -> Stream[T]
```

## `std/http`
Requests to web servers, and web servers that answer them.

`HttpParts`, `HttpServer`, `HttpSetup`, `HttpsClient`, and `HttpsServer` work only in native programs (`[PKG-03]`).

- `Stream`, an opaque type. An answer whose body is read in parts. `Http.close` ends its use. Traits: `Debug`.
- `Server`, an opaque type. A web server that waits for requests. `HttpServer.stop` ends its use.
- `Asked`, an opaque type. A request that waits to be answered.
- `Writer`, an opaque type. A body that is sent in parts. `HttpParts.stop` ends its use.

```ml
/// The kind of an HTTP request.
pub type Method =
  | Get
  | Head
  | Post
  | Put
  | Patch
  | Delete
  | Options
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// One name and value sent with a request or an answer.
pub type Header = { name: String, value: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A request to send to a web server.
pub type Request = {
  method: Method,
  url: String,
  headers: Array[Header],
  body: Array[u8],
  /// Whether an answer that points to another address is followed. A server does not read it.
  follows_redirects: Bool,
}
  deriving (Eq, Debug)
// Traits: Eq, Debug, HasHeaders

/// An answer from a web server, with its whole body.
pub type Response = { status: u16, headers: Array[Header], body: Array[u8] }
  deriving (Eq, Debug)
// Traits: Eq, Debug, HasHeaders

/// Why an HTTP request or reading its answer failed.
pub type HttpError = { url: String, problem: HttpProblem }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What went wrong with an HTTP request or answer.
pub type HttpProblem =
  /// The URL could not be read, or does not start with `http` or `https`.
  | BadUrl
  /// The server refused the connection, with the message of the system.
  | Refused(String)
  /// The name of the server was not found, with the message of the system.
  | NameNotFound(String)
  /// The platform stopped waiting for an answer, with the message of the system.
  | TimedOut(String)
  /// The connection was closed before the answer was whole, with the message of the system.
  | Closed(String)
  /// No answer came back for another reason, with the message of the system.
  | NoAnswer(String)
  /// The body of the answer is not UTF-8.
  | NotText
  /// The port is used by another server.
  | InUse
  /// The program may not do this here, such as listen at this address.
  | NotAllowed
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Requests to web servers. Its operations wait, so other tasks can run meanwhile.
pub effect Http {
  /// Sends a request and waits for the status and headers of the answer.
  fn open(request: Request) -> Stream does Fail[HttpError]
  /// The next bytes of the body, at most `count`, and at least one unless the body has ended. At
  /// the end, the array is empty.
  fn read(stream: local Stream, count: usize) -> Array[u8] does Fail[HttpError]
  /// Ends the use of a stream, and stops the transfer if the body has not ended. Using it
  /// afterwards, or closing it twice, is a panic.
  fn close(stream: Stream) -> Unit
}

/// Web servers that answer requests. Its operations wait, so other tasks can run meanwhile.
pub effect HttpServer {
  /// Starts to take requests at `address`. Port 0 lets the system choose.
  fn listen(address: String) -> Server does Fail[HttpError]
  /// Waits for the next request of `server`, with its whole body.
  fn next(server: local Server) -> Asked does Fail[HttpError]
  /// Sends the answer for `asked`. Each request is answered once, and answering twice is a panic.
  fn answer(asked: Asked, response: Response) -> Unit does Fail[HttpError]
  /// Ends the use of a server. Requests that are not answered yet get no answer. Using it
  /// afterwards, or stopping it twice, is a panic.
  fn stop(server: Server) -> Unit
}

/// Bodies in parts: the body of a request that a server reads, and the bodies that a server or
/// the client sends. Its operations wait, so other tasks can run meanwhile.
pub effect HttpParts {
  /// Starts to take requests at `address`. `HttpServer.next` gives each request as soon as its
  /// head has come, with an empty body that is read in parts.
  fn listen(address: String) -> Server does Fail[HttpError]
  /// Sends the status and headers of the answer for `asked`. Its body follows with `write`.
  fn answer(asked: Asked, status: u16, headers: Array[Header]) -> Writer does Fail[HttpError]
  /// Sends the head of `request` without its body. The body follows with `write`, and `reply`
  /// gives the answer.
  fn send(request: Request) -> Writer does Fail[HttpError]
  /// Takes all of `bytes`, and returns when the platform can take more.
  fn write(writer: local Writer, bytes: Array[u8]) -> Unit does Fail[HttpError]
  /// Ends the body, so the other side sees it whole.
  fn end(writer: local Writer) -> Unit does Fail[HttpError]
  /// Ends the body of a request if it is not ended, and waits for the status and headers of the
  /// answer.
  fn reply(writer: local Writer) -> Stream does Fail[HttpError]
  /// Ends the use of a writer. A body that was not ended is broken off. Using it afterwards, or
  /// stopping it twice, is a panic.
  fn stop(writer: Writer) -> Unit
}

/// The keys of a server that speaks TLS, or of a client that presents a certificate: the paths of
/// two PEM files, with the certificate and those that lead from it to a root, and with its private
/// key.
pub type TlsKeys = { certificate: String, key: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Web servers that speak TLS, for `https` URLs. Their servers are used with the operations of
/// `HttpServer`. Its operations wait, so other tasks can run meanwhile.
pub effect HttpsServer {
  /// Reads the keys, and starts to take requests at `address` over TLS, with HTTP/2 or
  /// HTTP/1.1 as each client chooses. Port 0 lets the system choose.
  fn listen(address: String, keys: TlsKeys) -> Server does Fail[HttpError]
  /// Like `listen`, but `HttpServer.next` gives each request as soon as its head has come, with an
  /// empty body that is read in parts.
  fn listen_in_parts(address: String, keys: TlsKeys) -> Server does Fail[HttpError]
}

/// How a server listens. `settings()` gives the usual ones, to change with `with`.
pub type Settings = {
  /// How many connections the server has open at once. More wait until one closes.
  connections: usize,
  /// Whether `HttpServer.next` gives each request as soon as its head has come, with an empty
  /// body that is read in parts.
  in_parts: Bool,
  /// What a server needs to speak TLS, for `https` URLs.
  tls: Option[Tls],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How a server speaks TLS.
pub type Tls = { keys: TlsKeys, clients: Clients }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Whether a server asks its clients for certificates. The path is that of a PEM file with the
/// roots that the certificates must lead to.
pub type Clients =
  /// The server does not ask.
  | NotAsked
  /// A client may present a certificate. One that is not accepted ends the connection.
  | Optional(String)
  /// A client without a certificate that is accepted gets no answer.
  | Required(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Requests that present a certificate of the client. Its operation waits, so other tasks can run
/// meanwhile.
pub effect HttpsClient {
  /// Sends a request as `Http.open` does, and presents the certificate `keys` if the server asks
  /// for one.
  fn open(request: Request, keys: TlsKeys) -> Stream does Fail[HttpError]
}

/// Web servers with settings. They are used with the operations of `HttpServer`. Its operation
/// waits, so other tasks can run meanwhile.
pub effect HttpSetup {
  /// Starts to take requests at `address`. Port 0 lets the system choose.
  fn listen(address: String, settings: Settings) -> Server does Fail[HttpError]
}

/// A request or an answer, which has headers.
pub trait HasHeaders {
  /// The headers, in order.
  fn header_list(self) -> Array[Header]
  /// The same value with `headers` in place of its headers.
  fn with_header_list(self, headers: Array[Header]) -> Self
}
```

```ml
/// Makes a writer from its number, so an own handler of `HttpParts` can return one.
fn writer(number: i32) -> Writer

/// The number of a writer, which the handler of `HttpParts` gave it.
fn writer_number(writer: local Writer) -> i32

/// Makes a stream from its number, status, and headers, so an own handler of `Http` can return one.
fn stream(number: i32, status: u16, headers: Array[Header]) -> Stream

/// The number of a stream, which the handler of `Http` gave it.
fn number(stream: local Stream) -> i32

/// The status code of a stream's answer, such as 200 or 404.
fn status(stream: local Stream) -> u16

/// The headers of a stream's answer.
fn headers(stream: local Stream) -> Array[Header]

/// Makes a server from its number and address, so an own handler of `HttpServer` can return one.
fn server(number: i32, address: String) -> Server

/// Makes a waiting request from its number, a request, and the address it came from.
fn asked(number: i32, request: Request, from: String) -> Asked

/// The waiting request with the name in the certificate of its client.
fn with_client(asked: Asked, name: String) -> Asked

/// The name in the certificate that the client of a waiting request presented, as `client_name`
/// gives it.
fn client(asked: local Asked) -> Option[String]

/// The request of a waiting request.
fn request_of(asked: local Asked) -> Request

/// The address that a waiting request came from.
fn from(asked: local Asked) -> String

/// The address that a server listens on, with the port that the system chose.
fn address(server: local Server) -> String

/// The usual settings: 10000 connections, whole bodies, and no TLS.
fn settings() -> Settings

/// A request with no headers and an empty body.
fn request(method: Method, url: String) -> Request

/// The request for only this address: an answer that points to another one, such as one with the
/// status 302, is the answer. So nobody else gets the headers and the body.
fn without_redirects(request: local Request) -> Request

/// `message` with one header `name`, in place of the first one with this name without regard to
/// case, or at the end. Other headers with this name are left out.
fn with_header[T: HasHeaders](message: T, name: String, value: String) -> T

/// `message` with one more header at the end, also if it has one with this name already, as for
/// `set-cookie`.
fn add_header[T: HasHeaders](message: T, name: String, value: String) -> T

/// The request with `body` as its bytes.
fn with_body(request: local Request, body: Array[u8]) -> Request

/// The request with `text` as its body, written in UTF-8.
fn with_text(request: local Request, text: local String) -> Request

/// Opens a stream for `request`, runs `body` with it, and closes it however `body` ends. The
/// stream cannot be kept.
fn opened[T, E](
  request: Request,
  body: fn(local Stream) -> T does (Http, E),
) -> T does Http, Fail[HttpError], E

/// Sends `request`, reads its whole body, and closes the stream. Fails if the body has more than
/// 100 MiB: `send_at_most` takes another limit, and `opened` gives the body in parts.
fn send(request: Request) -> Response does Http, Fail[HttpError]

/// Sends `request` and reads its whole body, as `send` does, but fails if the body has more than
/// `most` bytes.
fn send_at_most(request: Request, most: usize) -> Response does Http, Fail[HttpError]

/// Runs `body`, and presents the certificate `keys` to each server that asks for one during its
/// requests.
fn with_certificate[T, E](
  keys: TlsKeys,
  body: fn() -> T does (Http, E),
) -> T does Http, HttpsClient, E

/// Sends the head of `request`, lets `body` write the body of the request in parts, and reads the
/// whole answer. The `body` field of `request` is not sent.
fn send_stream[E](
  request: Request,
  body: fn(local Writer) -> Unit does (HttpParts, Fail[HttpError], E),
) -> Response does Http, HttpParts, Fail[HttpError], E

/// Sends `bytes` as the next part of a body, and returns when the platform can take more.
fn write(out: local Writer, bytes: Array[u8]) -> Unit does HttpParts, Fail[HttpError]

/// Sends `text` in UTF-8 as the next part of a body.
fn write_text(out: local Writer, text: String) -> Unit does HttpParts, Fail[HttpError]

/// The body of the request whose function runs in this task, as a stream to read with
/// `Http.read`. Panics outside of a request function, or for another request.
fn body_stream(request: Request) -> Stream

/// The name in the certificate that the client of the request presented: the common name of its
/// subject. `None` if the client presented none, or the server did not ask. `request` is the one
/// whose function runs in this task. Panics outside of a request function, or for another request.
fn client_name(request: Request) -> Option[String]

/// Answers the request whose function runs in this task: sends `status` and `headers` at once,
/// lets `body` write the body in parts, and ends it. Gives a response with an empty body, which
/// `serve` does not send again. Panics outside of a request function, or if the request is
/// answered already.
fn response_stream[E](
  status: u16,
  headers: Array[Header],
  body: fn(local Writer) -> Unit does (HttpParts, Fail[HttpError], E),
) -> Response does HttpParts, Fail[HttpError], E

/// Sends a `Get` request to `url` and reads its whole answer.
fn get(url: String) -> Response does Http, Fail[HttpError]

/// Sends a `Post` request to `url` with `text` as UTF-8 and reads its whole answer.
fn post(url: String, text: local String) -> Response does Http, Fail[HttpError]

/// Whether the status of `response` is from 200 to 299.
fn is_ok(response: local Response) -> Bool

/// The value of the first header of `message` with `name`, without regard to case.
fn header[T: HasHeaders](message: T, name: local String) -> Option[String]

/// The values of all headers of `message` with `name`, without regard to case, in order.
fn header_values[T: HasHeaders](message: T, name: local String) -> Array[String]

/// The value of the cookie `name` that a browser sent with `message`, in its header `cookie`.
fn cookie[T: HasHeaders](message: T, name: local String) -> Option[String]

/// The body of `response` as UTF-8 text. Fails with `NotText` if it is not UTF-8.
fn text(response: local Response) -> String does Fail[HttpError]

/// Makes a response with `text` as UTF-8 and a `text/plain` content type.
fn response(status: u16, text: local String) -> Response

/// Makes a response with `text` as UTF-8 and an `application/json` content type.
fn json(status: u16, text: local String) -> Response

/// Makes a response with an empty body and a `location` header with `location`.
fn redirect(status: u16, location: String) -> Response

/// The path of `request`, before its `?`, with its `%` codes as they came.
fn path(request: local Request) -> String

/// The first value in the query of `request` with `name`, with `%` codes and `+` read as the
/// characters they stand for.
fn query(request: local Request, name: local String) -> Option[String]

/// One segment of a path with its `%` codes read. `+` stays as it is. A `%` code that cannot be
/// read stays as it is, and so does the whole text if its bytes are not UTF-8.
fn decode_segment(text: String) -> String

/// One segment of a path with `%` codes: every byte of its UTF-8 other than a letter of English, a
/// digit, `-`, `_`, `.`, and `~` becomes `%` and two hex digits, so `/` is `%2F`.
fn encode_segment(text: local String) -> String

/// A query without its `?`, as in `q=tea%20%26%20cake&page=2`: names and values with `%` codes
/// as `encode_segment` writes them, `=` between a name and its value, and `&` between pairs.
fn encode_query(pairs: local Array[(String, String)]) -> String

/// Listens at `address` and answers each request with `handler` in a task of its own. A failure of
/// `handler` gives that request a 500, its `Display` text goes to the standard error output, and
/// the server goes on. So the failure is not one of the effects of `serve`.
fn serve[X: Display, E](
  address: String,
  handler: kept fn(Request) -> Response does (Async, Fail[X], E),
) -> Unit does HttpServer, Async, Fail[HttpError], E

/// Like `serve`, but each request reaches `handler` as soon as its head has come, and
/// `body_stream` reads its body in parts. Only the program limits the size of a body.
fn serve_in_parts[X: Display, E](
  address: String,
  handler: kept fn(Request) -> Response does (Async, Fail[X], E),
) -> Unit does HttpServer, HttpParts, Async, Fail[HttpError], E

/// Like `serve`, but over TLS with the keys `keys`, for `https` URLs.
fn serve_tls[X: Display, E](
  address: String,
  keys: TlsKeys,
  handler: kept fn(Request) -> Response does (Async, Fail[X], E),
) -> Unit does HttpServer, HttpsServer, Async, Fail[HttpError], E

/// Like `serve_in_parts`, but over TLS with the keys `keys`, for `https` URLs.
fn serve_tls_in_parts[X: Display, E](
  address: String,
  keys: TlsKeys,
  handler: kept fn(Request) -> Response does (Async, Fail[X], E),
) -> Unit does HttpServer, HttpsServer, Async, Fail[HttpError], E

/// Like `serve`, but with settings.
fn serve_with[X: Display, E](
  address: String,
  settings: Settings,
  handler: kept fn(Request) -> Response does (Async, Fail[X], E),
) -> Unit does HttpServer, HttpSetup, Async, Fail[HttpError], E
```

## `std/i16`
Functions for `i16`.

```ml
/// Reads a whole number such as `12` or `-12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> i16 does Fail[ParseError]

fn to_i32(value: i16) -> i32

fn to_i64(value: i16) -> i64

fn to_f64(value: i16) -> f64

fn to_f32(value: i16) -> f32

fn try_to_i8(value: i16) -> Option[i8]

fn try_to_u8(value: i16) -> Option[u8]

fn try_to_u16(value: i16) -> Option[u16]

fn try_to_u32(value: i16) -> Option[u32]

fn try_to_u64(value: i16) -> Option[u64]

fn try_to_usize(value: i16) -> Option[usize]

fn checked_add(value: i16, other: i16) -> Option[i16]

fn checked_sub(value: i16, other: i16) -> Option[i16]

fn checked_mul(value: i16, other: i16) -> Option[i16]

fn checked_neg(value: i16) -> Option[i16]

/// `None` if `other` is zero, or if the result does not fit.
fn checked_div(value: i16, other: i16) -> Option[i16]

/// `None` if `other` is zero.
fn checked_rem(value: i16, other: i16) -> Option[i16]

fn saturating_add(value: i16, other: i16) -> i16

fn saturating_sub(value: i16, other: i16) -> i16

fn saturating_mul(value: i16, other: i16) -> i16

fn saturating_neg(value: i16) -> i16

fn wrapping_add(value: i16, other: i16) -> i16

fn wrapping_sub(value: i16, other: i16) -> i16

fn wrapping_mul(value: i16, other: i16) -> i16

fn wrapping_neg(value: i16) -> i16

fn bit_and(value: i16, other: i16) -> i16

fn bit_or(value: i16, other: i16) -> i16

fn bit_xor(value: i16, other: i16) -> i16

fn bit_not(value: i16) -> i16

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 16 or more, the width of `i16`; `checked_shift_left` gives `None` instead.
fn shift_left(value: i16, count: usize) -> i16

/// `value` moved `count` bits to the right. Panics if `count` is 16 or more, the width of `i16`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: i16, count: usize) -> i16

/// `shift_left`, or `None` if `count` is 16 or more, the width of `i16`.
fn checked_shift_left(value: i16, count: usize) -> Option[i16]

/// `shift_right`, or `None` if `count` is 16 or more, the width of `i16`.
fn checked_shift_right(value: i16, count: usize) -> Option[i16]

/// The larger of `value` and `other`.
fn max(value: i16, other: i16) -> i16

/// The smaller of `value` and `other`.
fn min(value: i16, other: i16) -> i16

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: i16, low: i16, high: i16) -> i16

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: i16, low: i16, high: i16) -> Option[i16]

/// `value` without its sign. Panics when the smallest value has no positive counterpart;
/// `checked_abs` gives `None` instead.
fn abs(value: i16) -> i16

/// `value` without its sign, or `None` when the smallest value has no positive counterpart.
fn checked_abs(value: i16) -> Option[i16]

/// `-1` for a negative value, `1` for a positive value, and `0` for zero.
fn signum(value: i16) -> i16

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: i16, exponent: u32) -> i16

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: i16, exponent: u32) -> Option[i16]
```

## `std/i32`
Functions for `i32`.

```ml
/// Reads a whole number such as `12` or `-12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> i32 does Fail[ParseError]

fn to_i64(value: i32) -> i64

fn to_f64(value: i32) -> f64

fn round_to_f32(value: i32) -> f32

fn try_to_i8(value: i32) -> Option[i8]

fn try_to_i16(value: i32) -> Option[i16]

fn try_to_u8(value: i32) -> Option[u8]

fn try_to_u16(value: i32) -> Option[u16]

fn try_to_u32(value: i32) -> Option[u32]

fn try_to_u64(value: i32) -> Option[u64]

fn try_to_usize(value: i32) -> Option[usize]

fn checked_add(value: i32, other: i32) -> Option[i32]

fn checked_sub(value: i32, other: i32) -> Option[i32]

fn checked_mul(value: i32, other: i32) -> Option[i32]

fn checked_neg(value: i32) -> Option[i32]

/// `None` if `other` is zero, or if the result does not fit.
fn checked_div(value: i32, other: i32) -> Option[i32]

/// `None` if `other` is zero.
fn checked_rem(value: i32, other: i32) -> Option[i32]

fn saturating_add(value: i32, other: i32) -> i32

fn saturating_sub(value: i32, other: i32) -> i32

fn saturating_mul(value: i32, other: i32) -> i32

fn saturating_neg(value: i32) -> i32

fn wrapping_add(value: i32, other: i32) -> i32

fn wrapping_sub(value: i32, other: i32) -> i32

fn wrapping_mul(value: i32, other: i32) -> i32

fn wrapping_neg(value: i32) -> i32

fn bit_and(value: i32, other: i32) -> i32

fn bit_or(value: i32, other: i32) -> i32

fn bit_xor(value: i32, other: i32) -> i32

fn bit_not(value: i32) -> i32

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 32 or more, the width of `i32`; `checked_shift_left` gives `None` instead.
fn shift_left(value: i32, count: usize) -> i32

/// `value` moved `count` bits to the right. Panics if `count` is 32 or more, the width of `i32`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: i32, count: usize) -> i32

/// `shift_left`, or `None` if `count` is 32 or more, the width of `i32`.
fn checked_shift_left(value: i32, count: usize) -> Option[i32]

/// `shift_right`, or `None` if `count` is 32 or more, the width of `i32`.
fn checked_shift_right(value: i32, count: usize) -> Option[i32]

/// The larger of `value` and `other`.
fn max(value: i32, other: i32) -> i32

/// The smaller of `value` and `other`.
fn min(value: i32, other: i32) -> i32

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: i32, low: i32, high: i32) -> i32

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: i32, low: i32, high: i32) -> Option[i32]

/// `value` without its sign. Panics when the smallest value has no positive counterpart;
/// `checked_abs` gives `None` instead.
fn abs(value: i32) -> i32

/// `value` without its sign, or `None` when the smallest value has no positive counterpart.
fn checked_abs(value: i32) -> Option[i32]

/// `-1` for a negative value, `1` for a positive value, and `0` for zero.
fn signum(value: i32) -> i32

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: i32, exponent: u32) -> i32

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: i32, exponent: u32) -> Option[i32]
```

## `std/i64`
Functions for `i64`.

```ml
/// Reads a whole number such as `12` or `-12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> i64 does Fail[ParseError]

fn round_to_f64(value: i64) -> f64

fn round_to_f32(value: i64) -> f32

fn try_to_i8(value: i64) -> Option[i8]

fn try_to_i16(value: i64) -> Option[i16]

fn try_to_i32(value: i64) -> Option[i32]

fn try_to_u8(value: i64) -> Option[u8]

fn try_to_u16(value: i64) -> Option[u16]

fn try_to_u32(value: i64) -> Option[u32]

fn try_to_u64(value: i64) -> Option[u64]

fn try_to_usize(value: i64) -> Option[usize]

fn checked_add(value: i64, other: i64) -> Option[i64]

fn checked_sub(value: i64, other: i64) -> Option[i64]

fn checked_mul(value: i64, other: i64) -> Option[i64]

fn checked_neg(value: i64) -> Option[i64]

/// `None` if `other` is zero, or if the result does not fit.
fn checked_div(value: i64, other: i64) -> Option[i64]

/// `None` if `other` is zero.
fn checked_rem(value: i64, other: i64) -> Option[i64]

fn saturating_add(value: i64, other: i64) -> i64

fn saturating_sub(value: i64, other: i64) -> i64

fn saturating_mul(value: i64, other: i64) -> i64

fn saturating_neg(value: i64) -> i64

fn wrapping_add(value: i64, other: i64) -> i64

fn wrapping_sub(value: i64, other: i64) -> i64

fn wrapping_mul(value: i64, other: i64) -> i64

fn wrapping_neg(value: i64) -> i64

fn bit_and(value: i64, other: i64) -> i64

fn bit_or(value: i64, other: i64) -> i64

fn bit_xor(value: i64, other: i64) -> i64

fn bit_not(value: i64) -> i64

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 64 or more, the width of `i64`; `checked_shift_left` gives `None` instead.
fn shift_left(value: i64, count: usize) -> i64

/// `value` moved `count` bits to the right. Panics if `count` is 64 or more, the width of `i64`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: i64, count: usize) -> i64

/// `shift_left`, or `None` if `count` is 64 or more, the width of `i64`.
fn checked_shift_left(value: i64, count: usize) -> Option[i64]

/// `shift_right`, or `None` if `count` is 64 or more, the width of `i64`.
fn checked_shift_right(value: i64, count: usize) -> Option[i64]

/// The larger of `value` and `other`.
fn max(value: i64, other: i64) -> i64

/// The smaller of `value` and `other`.
fn min(value: i64, other: i64) -> i64

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: i64, low: i64, high: i64) -> i64

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: i64, low: i64, high: i64) -> Option[i64]

/// `value` without its sign. Panics when the smallest value has no positive counterpart;
/// `checked_abs` gives `None` instead.
fn abs(value: i64) -> i64

/// `value` without its sign, or `None` when the smallest value has no positive counterpart.
fn checked_abs(value: i64) -> Option[i64]

/// `-1` for a negative value, `1` for a positive value, and `0` for zero.
fn signum(value: i64) -> i64

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: i64, exponent: u32) -> i64

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: i64, exponent: u32) -> Option[i64]
```

## `std/i8`
Functions for `i8`.

```ml
/// Reads a whole number such as `12` or `-12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> i8 does Fail[ParseError]

fn to_i16(value: i8) -> i16

fn to_i32(value: i8) -> i32

fn to_i64(value: i8) -> i64

fn to_f64(value: i8) -> f64

fn to_f32(value: i8) -> f32

fn try_to_u8(value: i8) -> Option[u8]

fn try_to_u16(value: i8) -> Option[u16]

fn try_to_u32(value: i8) -> Option[u32]

fn try_to_u64(value: i8) -> Option[u64]

fn try_to_usize(value: i8) -> Option[usize]

fn checked_add(value: i8, other: i8) -> Option[i8]

fn checked_sub(value: i8, other: i8) -> Option[i8]

fn checked_mul(value: i8, other: i8) -> Option[i8]

fn checked_neg(value: i8) -> Option[i8]

/// `None` if `other` is zero, or if the result does not fit.
fn checked_div(value: i8, other: i8) -> Option[i8]

/// `None` if `other` is zero.
fn checked_rem(value: i8, other: i8) -> Option[i8]

fn saturating_add(value: i8, other: i8) -> i8

fn saturating_sub(value: i8, other: i8) -> i8

fn saturating_mul(value: i8, other: i8) -> i8

fn saturating_neg(value: i8) -> i8

fn wrapping_add(value: i8, other: i8) -> i8

fn wrapping_sub(value: i8, other: i8) -> i8

fn wrapping_mul(value: i8, other: i8) -> i8

fn wrapping_neg(value: i8) -> i8

fn bit_and(value: i8, other: i8) -> i8

fn bit_or(value: i8, other: i8) -> i8

fn bit_xor(value: i8, other: i8) -> i8

fn bit_not(value: i8) -> i8

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 8 or more, the width of `i8`; `checked_shift_left` gives `None` instead.
fn shift_left(value: i8, count: usize) -> i8

/// `value` moved `count` bits to the right. Panics if `count` is 8 or more, the width of `i8`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: i8, count: usize) -> i8

/// `shift_left`, or `None` if `count` is 8 or more, the width of `i8`.
fn checked_shift_left(value: i8, count: usize) -> Option[i8]

/// `shift_right`, or `None` if `count` is 8 or more, the width of `i8`.
fn checked_shift_right(value: i8, count: usize) -> Option[i8]

/// The larger of `value` and `other`.
fn max(value: i8, other: i8) -> i8

/// The smaller of `value` and `other`.
fn min(value: i8, other: i8) -> i8

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: i8, low: i8, high: i8) -> i8

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: i8, low: i8, high: i8) -> Option[i8]

/// `value` without its sign. Panics when the smallest value has no positive counterpart;
/// `checked_abs` gives `None` instead.
fn abs(value: i8) -> i8

/// `value` without its sign, or `None` when the smallest value has no positive counterpart.
fn checked_abs(value: i8) -> Option[i8]

/// `-1` for a negative value, `1` for a positive value, and `0` for zero.
fn signum(value: i8) -> i8

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: i8, exponent: u32) -> i8

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: i8, exponent: u32) -> Option[i8]
```

## `std/json`
JSON values, how they are read from text and written as text, and how values of other types become JSON and back.

```ml
/// A JSON value. The fields of an object keep their order.
pub type Json =
  | Null
  | Boolean(Bool)
  | Number(f64)
  | Text(String)
  | List(Array[Json])
  | Object(Array[(String, Json)])
  deriving (Eq, Debug)
// Traits: Eq, Debug, Encode, Decode, ToPart, FromColumn

/// Why JSON could not be read, or does not fit a type.
pub type DecodeError = {
  /// Where in the input the problem is, for people, such as `items[3].price` or `character 17`.
  place: String,
  /// The same place for programs: the names of the fields and the positions of the elements, from
  /// the outside in, a position as its digits, such as `["items", "3", "price"]`. Empty for a
  /// place that is not inside a value, such as `character 17`.
  at: Array[String],
  problem: String,
  /// Whether the JSON has the form of the type, and the function that checks the values of an
  /// opaque type refused it (MOD-21), so that the value is wrong rather than its form.
  by_check: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Types whose values can be written as JSON (TYP-26).
pub trait Encode {
  /// Returns the JSON value of `self`.
  fn encode(self) -> Json

  /// Whether the type is `String`, or an opaque type around it, so that a value can be the name of
  /// a field. A `Map` with such keys becomes an object.
  fn is_text() -> Bool { false }

  /// Whether `null` is the JSON of a value of the type. An `Option` of such a type cannot use
  /// `null` for `None` alone, so it writes `Some(x)` as `{"some": x}`.
  fn can_be_null() -> Bool { false }
}

/// Types whose values can be read from JSON (TYP-26).
pub trait Decode {
  /// Reads a value of this type from `json`. Fails with `DecodeError` if `json` is not a value of
  /// this type.
  fn decode(json: Json) -> Self does Fail[DecodeError]

  /// The same as `Encode.is_text`.
  fn is_text() -> Bool { false }

  /// The same as `Encode.can_be_null`.
  fn can_be_null() -> Bool { false }
}
```

```ml
/// Reads a JSON value from text.
fn parse(text: local String) -> Json does Fail[DecodeError]

/// The value as text, without spaces: the fields of an object in their order, the escapes `\"`,
/// `\\`, `\n`, `\r`, `\t`, and `\u00` with two small hex digits for another character before the
/// space in a string, and a number as `null` if JSON does not have it, a whole number below 10^15
/// without `.`, and another one as its text.
fn to_text(json: local Json) -> String

/// The value of the field `name` of an object.
fn field(json: local Json, name: local String) -> Option[Json]

/// Writes a value as JSON text.
fn encode_text[T: Encode](value: T) -> String

/// Reads a value from JSON text.
fn decode_text[T: Decode](text: local String) -> T does Fail[DecodeError]

/// Fails because the JSON is not what a type needs.
fn expected[T](what: local String, found: local Json) -> T does Fail[DecodeError]

/// Runs `decode`. If it fails, the place of the failure is inside of the field `name`. A name that
/// is not a plain word is shown as `["the name"]`, so that it cannot be taken for something else.
fn inside[T](
  name: local String,
  decode: fn() -> T does Fail[DecodeError],
) -> T does Fail[DecodeError]

/// Runs `decode`. If it fails, the place of the failure is inside of the element at `position` of
/// a list: `[3]`.
fn inside_element[T](
  position: usize,
  decode: fn() -> T does Fail[DecodeError],
) -> T does Fail[DecodeError]

/// Reads the field `name` of an object. A field that is not there is read as `null`, which only
/// fits a type that has `null` (TYP-39).
fn decode_field[T: Decode](json: Json, name: local String) -> T does Fail[DecodeError]

/// Reads the name of the variant from the JSON of a value of a sum type (TYP-26).
fn decode_variant(json: Json) -> String does Fail[DecodeError]

/// Reads the value at `position` of a variant that has `count` values without names (TYP-26).
fn decode_value[T: Decode](
  json: local Json,
  position: usize,
  count: usize,
) -> T does Fail[DecodeError]

/// Passes a value that was read to the function that checks the values of an opaque type. If the
/// function fails, reading fails with the text of its error, and with `by_check` (MOD-21).
fn checked[A, T, X: Display](
  value: A,
  check: fn(A) -> T does Fail[X],
) -> T does Fail[DecodeError]

/// Fails because a sum type has no variant with this name (TYP-39).
fn unknown_variant[T](name: local String) -> T does Fail[DecodeError]
```

## `std/kafka`
Kafka as an effect: messages that are kept before the program goes on, and groups of programs that share out messages, each of which is done only when the function for it returned.

Works only in native programs (`[PKG-03]`).

- `Member`, an opaque type. A member of a group. `Messages.leave` ends the membership.
- `Client`, an opaque type. Connections to servers. `Kafka.close` ends their use.

```ml
/// A name and a value that go with a message, next to its key and its value.
pub type Header = { name: String, value: Array[u8] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A message to send. Messages of a topic with the same key go to the same partition, so they
/// stay in order. A topic that keeps only the last message of each key forgets a key whose
/// `value` is `None`.
pub type Message = {
  topic: String,
  key: Option[Array[u8]],
  value: Option[Array[u8]],
  headers: Array[Header],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Where Kafka keeps a message: its topic, one of the partitions of the topic, and the number of
/// the message in the partition.
pub type Place = { topic: String, partition: i32, offset: i64 }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// A message that came.
pub type Received = {
  place: Place,
  /// When it was sent, or kept, as the topic is set.
  time: Time,
  key: Option[Array[u8]],
  value: Option[Array[u8]],
  headers: Array[Header],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why Kafka did not do what was asked.
pub type KafkaError =
  /// No server could be reached, or it refused the login, with the reason.
  | NotConnected(String)
  /// A time limit ran out. The text says whether a message may have been kept.
  | TimedOut(String)
  /// There is no topic with this name.
  | NoTopic(String)
  /// The server refused for another reason, with the name that Kafka gives it, such as
  /// `TOPIC_AUTHORIZATION_FAILED`. The name is empty if the client refused already.
  | Rejected { code: String, message: String }
  /// The value of a message is not what the program reads it as.
  | Unreadable { place: Place, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Which messages a group that is new begins with.
pub type Start =
  /// With the first ones that are still kept.
  | Oldest
  /// With those that are sent after its first member came.
  | Newest
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Programs that share out the messages of topics: each partition belongs to one member.
pub type Group = {
  /// The name, which every member has.
  name: String,
  topics: Array[String],
  start: Start,
  /// How many messages this member handles at the same time, each of another partition.
  at_once: usize,
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Topics of messages. Its operations wait, so other tasks can run meanwhile. Programs use the
/// functions of this module, which perform them.
pub effect Messages {
  /// Sends messages in their order, and waits until every one is kept. If it fails, some of them
  /// may be kept.
  fn send(messages: Array[Message]) -> Array[Place] does Fail[KafkaError]
  /// Becomes a member of a group.
  fn join(group: Group) -> Member does Fail[KafkaError]
  /// Waits for a message of a partition of which no message is being handled. `None` says that no
  /// more will come, which Kafka never says, but a handler for tests does.
  fn next(member: Member) -> Option[Received] does Fail[KafkaError]
  /// Says that a message is done. It does not wait.
  fn done(member: Member, place: Place) -> Unit
  /// Ends the membership, and waits until Kafka knows which messages are done.
  fn leave(member: Member) -> Unit
}

/// How a program says who it is.
pub type Login =
  /// It does not.
  | Nobody
  /// SASL `PLAIN`, which gives the server the password.
  | Plain { user: String, password: String }
  /// SASL `SCRAM-SHA-256`.
  | Scram256 { user: String, password: String }
  /// SASL `SCRAM-SHA-512`.
  | Scram512 { user: String, password: String }

/// How to reach Kafka, and how long to try.
pub type Options = {
  /// Some of the servers, such as `one.example.com:9093,two.example.com:9093`; they name the
  /// others. Connections are encrypted and the certificates of the servers checked, unless
  /// `plaintext://` stands in front.
  servers: String,
  login: Login,
  /// How long connecting can take, and how long a message can take until it is kept.
  limit: Duration,
}
// Traits: Eq, Debug

/// The client of Kafka, which only the native target has. `connect` performs its operations.
pub effect Kafka {
  /// Connects to a server, so that wrong ones or a wrong password are a failure at once.
  fn open(options: Options) -> Client does Fail[KafkaError]
  /// Like `Messages.send`.
  fn send(client: local Client, messages: Array[Message]) -> Array[Place] does Fail[KafkaError]
  /// Like `Messages.join`.
  fn join(client: local Client, group: Group) -> Member does Fail[KafkaError]
  /// Like `Messages.next`.
  fn next(member: Member) -> Option[Received] does Fail[KafkaError]
  /// Like `Messages.done`.
  fn done(member: Member, place: Place) -> Unit
  /// Like `Messages.leave`.
  fn leave(member: Member) -> Unit
  /// Closes the connections.
  fn close(client: Client) -> Unit
}
```

```ml
/// Makes a message with bytes.
fn bytes(topic: String, value: Array[u8]) -> Message

/// Makes a message with a text.
fn text(topic: String, value: local String) -> Message

/// Makes a message with a value as JSON.
fn json[T: Encode](topic: String, value: T) -> Message

/// The message with a key.
fn with_key(message: Message, key: local String) -> Message

/// The message with one more header.
fn with_header(message: Message, name: String, value: local String) -> Message

/// A message for another topic with the key, the value, and the headers of one that came, such as
/// for the messages that a program could not handle.
fn forward(received: Received, topic: String) -> Message

/// Reads the value of a message from JSON. Fails with `Unreadable` if it is something else.
fn decode[T: Decode](received: local Received) -> T does Fail[KafkaError]

/// Reads the value of a message as a text. Fails with `Unreadable` if it is none.
fn decode_text(received: local Received) -> String does Fail[KafkaError]

/// The key of a message, if it has one that is a text.
fn key_text(received: local Received) -> Option[String]

/// The last header of a message with this name, if there is one and its value is a text.
fn header(received: local Received, name: local String) -> Option[String]

/// A group that starts with the oldest messages, and at most 10 messages at the same time.
fn group(name: String, topics: Array[String]) -> Group

/// Makes a member from a number, so an own handler of `Messages` can return one.
fn member_of(number: i64) -> Member

/// The number of a member, which the handler of `Messages` gave it.
fn number(member: local Member) -> i64

/// Sends a message and waits until every replica keeps it.
fn send(message: Message) -> Place does Messages, Fail[KafkaError]

/// Sends messages in their order and waits until every replica keeps them. If it fails, some of
/// them may be kept.
fn send_all(messages: Array[Message]) -> Array[Place] does Messages, Fail[KafkaError]

/// Calls `each` with every message that the group gives this member, until it is cancelled or
/// fails. A message is done when `each` returned. One whose `each` failed, panicked, or was
/// cancelled comes again, to this member or to another one, so `each` can see a message twice.
/// The messages of one partition come one after the other, and those of others at the same time.
fn consume[E](
  group: Group,
  each: kept fn(Received) -> Unit does (Async, E),
) -> Unit does Messages, Async, Fail[KafkaError], E

/// The options for servers: no login, and at most 30 seconds.
fn options(servers: String) -> Options

/// Connects to `servers`, runs `body` with them, and closes the connections however `body` ends.
fn connect[T, E](
  servers: String,
  body: fn() -> T does (Messages, E),
) -> T does Kafka, Fail[KafkaError], E

/// `connect` with options.
fn connect_with[T, E](
  options: Options,
  body: fn() -> T does (Messages, E),
) -> T does Kafka, Fail[KafkaError], E

/// Runs `body` with topics that are only in memory, for tests, and gives its result and all
/// messages: those of `given`, and then those that `body` sent. Each topic has one partition.
/// `consume` ends when its group is done with every message.
fn in_memory[T, E](
  given: Array[Message],
  body: fn() -> T does (Messages, E),
) -> (T, Array[Message]) does E
```

## `std/list`
Linked lists.

- `List[T]`, an opaque type. A linked list. `[first, ..rest]` creates one and takes it apart. The compiler knows the names of its variants. Traits: `Eq`, `Ord`, `Debug`, `Iter`, `Encode`, `Decode`.

```ml
/// The number of elements.
fn len[T](items: local List[T]) -> usize

/// Whether the list has no elements.
fn is_empty[T](items: local List[T]) -> Bool

/// The first element, or `None` if the list is empty.
fn first[T](items: local List[T]) -> Option[T]

/// The last element, or `None` if the list is empty.
fn last[T](items: local List[T]) -> Option[T]

/// The first element for which `condition` is true, or `None` if none fits.
fn find[T, E](items: local List[T], condition: fn(T) -> Bool does E) -> Option[T] does E

/// The position of the first element for which `condition` is true, counted from zero, or `None`
/// if none fits.
fn position[T, E](
  items: local List[T],
  condition: fn(T) -> Bool does E,
) -> Option[usize] does E

/// Whether `condition` is true for at least one element.
fn any[T, E](items: local List[T], condition: fn(T) -> Bool does E) -> Bool does E

/// Whether `condition` is true for every element.
fn all[T, E](items: local List[T], condition: fn(T) -> Bool does E) -> Bool does E

/// How many elements make `condition` true.
fn count[T, E](items: local List[T], condition: fn(T) -> Bool does E) -> usize does E

/// Whether `item` is one of the elements.
fn contains[T: Eq](items: local List[T], item: local T) -> Bool

/// The smallest element, or `None` if the list is empty. If several are equal, it gives the first
/// one.
fn min[T: Ord](items: local List[T]) -> Option[T]

/// The largest element, or `None` if the list is empty. If several are equal, it gives the first
/// one.
fn max[T: Ord](items: local List[T]) -> Option[T]

/// Changes each element.
fn map[A, B, E](items: local List[A], change: fn(A) -> B does E) -> List[B] does E

/// Keeps the elements for which `condition` is true.
fn filter[T, E](items: local List[T], condition: fn(T) -> Bool does E) -> List[T] does E

/// Changes each element into a list, and joins the results in order.
fn flat_map[A, B, E](items: local List[A], change: fn(A) -> List[B] does E) -> List[B] does E

/// Combines all elements into one value. It begins with `start`, and adds one element at a time.
fn fold[T, R, E](items: local List[T], start: R, combine: fn(R, T) -> R does E) -> R does E

/// A list with the elements of `items`, and then those of `others`.
fn concat[T](items: local List[T], others: List[T]) -> List[T]

/// A list with the same elements in the opposite order.
fn reverse[T](items: local List[T]) -> List[T]

/// The first `count` elements, or all elements if there are fewer.
fn take[T](items: local List[T], count: usize) -> List[T]

/// The elements after the first `count`, or an empty list if there are fewer.
fn skip[T](items: List[T], count: usize) -> List[T]

/// Pairs of elements from both lists, up to the end of the shorter one.
fn zip[A, B](items: List[A], others: List[B]) -> List[(A, B)]

/// Pairs of each element's position, counted from zero, and the element itself.
fn enumerate[T](items: local List[T]) -> List[(usize, T)]

/// The elements ordered from smallest to largest. Equal elements keep their order.
fn sort[T: Ord](items: local List[T]) -> List[T]

/// The elements ordered by `compare`. Equal elements keep their order.
fn sort_by[T](items: local List[T], compare: fn(T, T) -> Ordering) -> List[T]

/// An array with the same elements.
fn to_array[T](items: local List[T]) -> Array[T]

/// The first value that `change` gives as `Some`, or `None` if it never does.
fn find_map[A, B, E](
  items: local List[A],
  change: fn(A) -> Option[B] does E,
) -> Option[B] does E

/// Changes each element into an `Option`, and keeps the values of the `Some` ones.
fn filter_map[A, B, E](
  items: local List[A],
  change: fn(A) -> Option[B] does E,
) -> List[B] does E

/// A list with the elements of each inner list, in order.
fn flatten[T](items: local List[List[T]]) -> List[T]

/// A pair of the elements for which `condition` is true and those for which it is false, each in
/// order.
fn partition[T, E](
  items: local List[T],
  condition: fn(T) -> Bool does E,
) -> (List[T], List[T]) does E

/// The elements ordered by the key that `key` gives. Elements with equal keys keep their order.
fn sort_by_key[T, K: Ord](items: local List[T], key: fn(T) -> K) -> List[T]

/// The smallest element by `compare`, whose function has no effects, or `None` if the list is
/// empty. If several are equal, it gives the first one.
fn min_by[T](items: local List[T], compare: fn(T, T) -> Ordering) -> Option[T]

/// The largest element by `compare`, whose function has no effects, or `None` if the list is
/// empty. If several are equal, it gives the first one.
fn max_by[T](items: local List[T], compare: fn(T, T) -> Ordering) -> Option[T]

/// The total of all elements with `+`, or `None` if there are no elements. Panics if an addition
/// does not fit; `checked_sum` gives `None` instead.
fn sum[T: Add](items: local List[T]) -> Option[T]

/// `sum`, or `None` if an addition does not fit.
fn checked_sum[T: CheckedAdd](items: local List[T]) -> Option[T]

/// The elements joined with `separator` between them.
fn join(items: local List[String], separator: local String) -> String
```

## `std/log`
What a program says about its work: entries with a level, a message, and fields.

- `Field`, an opaque type. A name and a value that belong to an entry. `field` makes one. Traits: `Eq`, `Debug`.
- `Secret[T]`, an opaque type. A value that must not be read by accident, such as a password or a key. It has no `Encode` and no `Display`, so a program that puts it into a log, a text, or JSON does not compile, and neither does `deriving (Encode)` for a record that holds one. Its `Debug` is `(secret)`. Traits: `Debug`, `Decode`.

```ml
/// How much an entry matters. A later one matters more.
pub type Level =
  /// Only for somebody who looks for a mistake in the program.
  | Debug
  /// What the program did, as expected.
  | Info
  /// Something is wrong, and the program goes on with its work.
  | Warning
  /// Something could not be done.
  | Error
  deriving (Eq, Ord, Debug)
// Traits: Eq, Ord, Display, Debug

/// One entry of a log.
pub type Entry = { level: Level, message: String, fields: Array[Field] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Writing entries into a log, wherever its handler puts them.
pub effect Log {
  /// Writes one entry.
  fn write(entry: Entry) -> Unit
}

/// How `to_standard_error` writes an entry.
pub type Shape =
  /// For a person: `2026-12-18T19:31:52.004Z INFO order placed order=7 customer="Ada B"`.
  | Readable
  /// For a program: a JSON object with `time`, `level`, `message`, and `fields`.
  | JsonLines
  /// `Readable` if the standard error is a terminal, and `JsonLines` otherwise.
  | ByTerminal
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// A field with the name `name`. The value becomes JSON only if the entry is written.
fn field[T: Encode](name: String, value: T) -> Field

/// The name of a field.
fn name(field: local Field) -> String

/// The value of a field as JSON.
fn value(field: local Field) -> Json

/// Writes an entry with the level `Debug`. It is not named `debug`, which is the function of the trait
/// `Debug` for an entry.
fn detail(message: String, fields: Array[Field]) -> Unit does Log

/// Writes an entry with the level `Info`.
fn info(message: String, fields: Array[Field]) -> Unit does Log

/// Writes an entry with the level `Warning`.
fn warning(message: String, fields: Array[Field]) -> Unit does Log

/// Writes an entry with the level `Error`.
fn error(message: String, fields: Array[Field]) -> Unit does Log

/// Hides a value from logs.
fn secret[T](value: T) -> Secret[T]

/// The value of a secret, for the one place that needs it.
fn reveal[T](secret: Secret[T]) -> T

/// Runs `body`, and puts `fields` in front of those of every entry that it writes, also in tasks
/// that it starts.
fn with_fields[T, E](fields: Array[Field], body: fn() -> T does (Log, E)) -> T does Log, E

/// Runs `body` and writes each of its entries that has at least the level `least` as one line to
/// the standard error. Lines of several tasks do not mix. If two fields of an entry have the same
/// name, the last one counts.
fn to_standard_error[T, E](
  least: Level,
  shape: Shape,
  body: fn() -> T does (Log, E),
) -> T does StandardError, Clock, E

/// Runs `body` and gives its result with the entries that it wrote, for a test.
fn collected[T, E](body: fn() -> T does (Log, E)) -> (T, Array[Entry]) does E

/// Answers a request with `body`, and writes one entry `request` about it with the fields
/// `method`, `path`, `status`, and `millis`, the time that `body` took. Its level is `Error` from
/// status 500 on, and `Info` otherwise. If the request has an ID (`remote.request_id`), every entry
/// of `body` and this one have the field `request_id`.
///
/// If `body` fails, the answer is a 500 with an empty body, as in `http.serve`, and the entry has
/// the text of the failure in the field `failure`. If `body` is stopped, as when the caller went
/// away, the entry is `request stopped`, without a status.
fn request[X: Display, E](
  request: Request,
  body: fn() -> Response does (Fail[X], Log, E),
) -> Response does Log, Clock, E
```

## `std/map`
Maps, which keep values by their keys.  The entries are kept in a balanced tree, so finding, adding, and removing a key take logarithmic time. Going through a map visits its entries in the order of the keys.

- `Map[K, V]`, an opaque type. A map from keys to values. Traits: `Eq`, `Debug`, `Iter`, `ToAttribute`, `FromAttribute`, `Encode`, `Decode`.

```ml
/// An empty map.
fn new[K, V]() -> Map[K, V]

/// A map built from `(key, value)` pairs. For keys that are equal by `Ord`, the first key stays
/// and the last value wins.
fn from_array[K: Ord, V](pairs: local Array[(K, V)]) -> Map[K, V]

/// A map with the same entries, except that `key` is now linked to `value`. If an equal key
/// by `Ord` is already in the map, that earlier key stays and its value is replaced.
fn insert[K: Ord, V](map: local Map[K, V], key: K, value: V) -> Map[K, V]

/// The value linked to `key`, if it is in the map.
fn get[K: Ord, V](map: local Map[K, V], key: local K) -> Option[V]

/// The value linked to `key`, or `default` if `key` is not in the map.
fn get_or[K: Ord, V](map: local Map[K, V], key: local K, default: V) -> V

/// The value linked to `key`, or what `make` gives if `key` is not in the map.
fn get_or_else[K: Ord, V, E](
  map: local Map[K, V],
  key: local K,
  make: fn() -> V does E,
) -> V does E

/// A map where the value for `key` is replaced by calling `change` on the old value, if there
/// was one, or `None`. If an equal key by `Ord` is already in the map, that earlier key stays.
fn update[K: Ord, V, E](
  map: local Map[K, V],
  key: K,
  change: fn(Option[V]) -> V does E,
) -> Map[K, V] does E

/// Whether the map has `key`.
fn contains[K: Ord, V](map: local Map[K, V], key: local K) -> Bool

/// A map without `key`, if it had it.
fn remove[K: Ord, V](map: Map[K, V], key: local K) -> Map[K, V]

/// How many entries the map has.
fn len[K, V](map: local Map[K, V]) -> usize

/// Whether the map has no entries.
fn is_empty[K, V](map: local Map[K, V]) -> Bool

/// The entry with the smallest key, if the map is not empty.
fn first[K, V](map: local Map[K, V]) -> Option[(K, V)]

/// The entry with the largest key, if the map is not empty.
fn last[K, V](map: local Map[K, V]) -> Option[(K, V)]

/// Changes the value of each entry, in the order of the keys.
fn map_values[K, V, B, E](
  map: local Map[K, V],
  change: fn(K, V) -> B does E,
) -> Map[K, B] does E

/// Keeps the entries for which `condition` is true, in the order of the keys.
fn filter[K, V, E](
  map: local Map[K, V],
  condition: fn(K, V) -> Bool does E,
) -> Map[K, V] does E

/// Combines all entries into one value, in the order of the keys. It begins with `start`, and
/// adds one entry at a time.
fn fold[K, V, R, E](
  map: local Map[K, V],
  start: R,
  combine: fn(R, K, V) -> R does E,
) -> R does E

/// A map with the entries of both maps. Where both have a key that is equal by `Ord`, the key
/// of this map stays and the value from `other` wins.
fn merge[K: Ord, V](map: Map[K, V], other: Map[K, V]) -> Map[K, V]

/// A map with the entries of both maps, calling `combine(mine, theirs)` for a key that both
/// have. If two keys are equal by `Ord`, the key of this map stays.
fn merge_with[K: Ord, V, E](
  map: Map[K, V],
  other: Map[K, V],
  combine: fn(V, V) -> V does E,
) -> Map[K, V] does E

/// The entries of the map, in the order of the keys.
fn to_array[K, V](map: local Map[K, V]) -> Array[(K, V)]

/// The keys of the map, in order.
fn keys[K, V](map: local Map[K, V]) -> Array[K]

/// The values of the map, in the order of their keys.
fn values[K, V](map: local Map[K, V]) -> Array[V]
```

## `std/metrics`
Measurements of a program, kept in memory: counters, gauges, and histograms, and the page on which Prometheus reads them.

- `Counter`, an opaque type. A number that only grows, such as the orders since the program started. `counter` makes one.
- `Gauge`, an opaque type. A number that goes up and down, such as the open connections. `gauge` makes one.
- `Histogram`, an opaque type. How often values were in each of several ranges, such as the times of requests. `histogram` makes one.
- `Metric`, an opaque type. What is measured, as its page describes it. Traits: `Eq`.
- `Change`, an opaque type. A change of a measurement.

```ml
/// The measurements of a program, wherever its handler keeps them.
pub effect Metrics {
  /// Changes the number of `metric` that has these values as its labels.
  fn change(metric: Metric, labels: Array[String], change: Change) -> Unit
  /// All measurements in the text format of Prometheus.
  fn text() -> String
}
```

```ml
/// A counter. `name` consists of letters of English, digits, and `_`, does not start with a digit,
/// and ends with `_total` by custom. `help` says what it counts, and `labels` are the names of its
/// labels, in the order in which `count` gives their values. A label that has very many values,
/// such as the ID of a user, fills the memory. Panics if a name is not allowed.
fn counter(name: String, help: String, labels: Array[String]) -> Counter

/// A gauge, with the parameters of `counter`. Panics if a name is not allowed.
fn gauge(name: String, help: String, labels: Array[String]) -> Gauge

/// A histogram, with the parameters of `counter` and the upper ends of its ranges, such as
/// `[0.1, 0.5, 1.0]`. One more range has all larger values. Panics if a name is not allowed, or if
/// the ends do not grow.
fn histogram(name: String, help: String, labels: Array[String], ends: Array[f64]) -> Histogram

/// Adds 1 to the number of `counter` with these values of its labels. Panics if there are more or
/// fewer values than labels.
fn count(counter: Counter, labels: Array[String]) -> Unit does Metrics

/// Adds `amount` to the number of `counter`, as `count` adds 1. Panics if it is negative.
fn add(counter: Counter, labels: Array[String], amount: f64) -> Unit does Metrics

/// Sets the number of `gauge` with these values of its labels. Panics if there are more or fewer
/// values than labels.
fn set(gauge: Gauge, labels: Array[String], number: f64) -> Unit does Metrics

/// Adds `amount`, which can be negative, to the number of `gauge`. Panics as `set` does.
fn move_by(gauge: Gauge, labels: Array[String], amount: f64) -> Unit does Metrics

/// Puts `number` into its range of `histogram`. Panics if there are more or fewer values than
/// labels.
fn observe(histogram: Histogram, labels: Array[String], number: f64) -> Unit does Metrics

/// All measurements so far as the answer to a request of Prometheus. A measurement is there from
/// its first change on.
fn page() -> Response does Metrics

/// Runs `body`, and keeps its measurements in memory as long as it runs. Panics if two metrics
/// that are not the same have one name.
fn in_memory[T, E](body: fn() -> T does (Metrics, E)) -> T does E

/// Answers a request with `body`, and measures it: the histogram `http_request_duration_seconds`
/// with the labels `method` and `status`, whose `_count` is the number of requests, and the gauge
/// `http_requests_running`. A failure of `body` counts as status 500 and goes on. A request that is
/// stopped, as when the caller went away, is not in the histogram.
fn request[X, E](
  request: Request,
  body: fn() -> Response does (Fail[X], Metrics, E),
) -> Response does Metrics, Clock, Fail[X], E
```

## `std/net`
Network connections (TCP).

Works only in native programs (`[PKG-03]`).

- `Listener`, an opaque type. A listener that takes connections. `Net.stop` ends its use.
- `Connection`, an opaque type. A connection to another program. `Net.close` ends its use.

```ml
/// Why a network operation failed.
pub type NetError = { address: String, problem: NetProblem }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What went wrong with a network operation.
pub type NetProblem =
  /// The address cannot be read, or its name was not found.
  | BadAddress
  /// The port is used by another listener.
  | InUse
  /// Nobody listens at the address.
  | Refused
  /// The program may not use this address or the network.
  | NotAllowed
  /// The connection was lost.
  | Closed
  /// Another problem, with the message of the system.
  | Other(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Network connections (TCP). Its operations wait, so other tasks can run meanwhile.
pub effect Net {
  /// Starts to take connections at `address`. Port 0 lets the system choose.
  fn listen(address: String) -> Listener does Fail[NetError]
  /// Waits for the next connection of `listener`.
  fn accept(listener: local Listener) -> Connection does Fail[NetError]
  /// Opens a connection to another program at `address`.
  fn connect(address: String) -> Connection does Fail[NetError]
  /// The next bytes, at most `count`, and at least one unless the other side has ended its
  /// sending. At the end, the array is empty.
  fn read(connection: local Connection, count: usize) -> Array[u8] does Fail[NetError]
  /// Writes all bytes, and returns when the system has taken them.
  fn write(connection: local Connection, bytes: Array[u8]) -> Unit does Fail[NetError]
  /// Ends the use of a connection. Using it afterwards, or closing it twice, is a panic.
  fn close(connection: Connection) -> Unit
  /// Ends the use of a listener. Using it afterwards, or stopping it twice, is a panic.
  fn stop(listener: Listener) -> Unit
}
```

```ml
/// Makes a listener from its number and address, so an own handler of `Net` can return one.
fn listener(number: i32, address: String) -> Listener

/// Makes a connection from its number and peer address, so an own handler of `Net` can return one.
fn connection(number: i32, peer: String) -> Connection

/// The number of a connection, which the handler of `Net` gave it.
fn number(connection: local Connection) -> i32

/// The address that a listener listens on, with the port that the system chose.
fn address(listener: local Listener) -> String

/// The address of the other side of a connection.
fn peer(connection: local Connection) -> String

/// Listens at `address`, and runs `handler` in a task for each connection, each in a scope of
/// its own. A failure in a task that `handler` does not handle ends `serve`.
fn serve[E](
  address: String,
  handler: kept fn(Connection) -> Unit does (Net, Async, E),
) -> Unit does Net, Async, Fail[NetError], E

/// Connects to `address`, runs `body` with the connection, and closes it however `body` ends.
fn connected[T, E](
  address: String,
  body: fn(local Connection) -> T does (Net, E),
) -> T does Net, Fail[NetError], E

/// The next line of a connection without its line end, or `None` when the other side has ended.
fn read_line(connection: local Connection) -> Option[String] does Net, Fail[NetError]

/// Writes text to a connection as UTF-8.
fn write_text(
  connection: local Connection,
  text: local String,
) -> Unit does Net, Fail[NetError]
```

## `std/number`
What the types for numbers have in common.

```ml
/// Why text could not be read as a number.
pub type ParseError =
  /// The text is not a number.
  | NotANumber
  /// The type of the number is too small for it.
  | OutOfRange
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

## `std/objects`
Object storage as an effect: files with a key, which many programs read and write, whole or in parts, and links that let somebody without a key use one of them. `std/objects/server` keeps them on a server, `std/objects/folder` in a folder during development, and `std/objects/memory` in memory for tests.

Works only in native programs (`[PKG-03]`).

```ml
/// What is said about an object when it is written. `about` makes one, to change with `with`.
pub type About = {
  /// The kind of its content, such as `image/png`.
  kind: String,
  /// Names and values that the program keeps with it. A name has small letters, digits, and `-`. All
  /// of them together have at most 2000 bytes.
  metadata: Array[(String, String)],
  /// How long a browser keeps it, such as `max-age=3600`.
  cache: Option[String],
  /// What a browser does with it, such as `attachment; filename="tea.pdf"`.
  disposition: Option[String],
  /// How its bytes are packed, such as `gzip`. A browser unpacks them, and this module does not.
  encoding: Option[String],
}
  deriving (Eq, Debug, Encode, Decode)
// Traits: Eq, Debug, Encode, Decode

/// What is known about an object.
pub type Info = {
  key: String,
  size: u64,
  changed: Time,
  /// A text that is another one when the bytes are.
  version: String,
  about: About,
  /// The SHA-256 of its bytes in hexadecimal digits. An object that was written in parts has none.
  sha256: Option[String],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// An object with its bytes, or with some of them.
pub type Object = { info: Info, bytes: Array[u8] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// An object in a list.
pub type Item = { key: String, size: u64, changed: Time, version: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Which objects a list has, in the order of their keys. `search` makes one, to change with `with`.
pub type Search = {
  /// What their keys start with.
  prefix: String,
  /// Whether keys that have a `/` after the prefix are put together, as files in a folder are.
  by_folder: Bool,
  /// How many are in one page, at most 1000.
  limit: usize,
  /// Where the page starts, which only `next` of the page before knows.
  start: Option[String],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A part of a list.
pub type Page = {
  items: Array[Item],
  /// The beginnings that keys were put together by, such as `photos/2026/`.
  folders: Array[String],
  /// The search for the next page, if there is one.
  next: Option[Search],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// When an object is written.
pub type Condition =
  | Always
  /// Only if there is none with this key.
  | IfAbsent
  /// Only if the one that is there has this version.
  | IfVersion(String)
  deriving (Eq, Debug, Encode, Decode)
// Traits: Eq, Debug, Encode, Decode

/// An object that is being written in parts. It can be kept as JSON, so that another program goes on.
pub type Upload = { key: String, id: String }
  deriving (Eq, Debug, Encode, Decode)
// Traits: Eq, Debug, Encode, Decode

/// A part that was written, counted from 1.
pub type Part = { number: usize, version: String, size: u64 }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a link is for.
pub type Purpose =
  /// Reading an object, which a browser saves under the name `save_as` if there is one.
  | Download { key: String, save_as: Option[String] }
  /// Writing an object, with exactly `size` bytes if there is one.
  | UploadWhole { key: String, about: About, only: Condition, size: Option[u64] }
  /// Writing a part of one.
  | UploadPart { upload: Upload, number: usize, size: Option[u64] }
  deriving (Eq, Debug, Encode, Decode)
// Traits: Eq, Debug, Encode, Decode

/// A request that somebody can send for some time, without a key.
pub type Link = {
  method: Method,
  url: String,
  /// The headers that the request has to have.
  headers: Array[Header],
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why something could not be done with an object.
pub type ObjectError =
  /// There is no object with this key.
  | NotFound(String)
  /// The condition does not hold for the object with this key: it is there, or another version is.
  | Changed(String)
  /// The storage does not let this program do it, with the reason.
  | NotAllowed(String)
  /// The object has more bytes than the limit.
  | TooLarge { key: String, most: usize }
  /// The bytes of the object with this key are not those that were written.
  | Damaged(String)
  /// What was asked for is not possible, with the reason.
  | Invalid(String)
  /// The storage did not answer in time, or not in a way that can be read. Whether it did what was
  /// asked is not known.
  | NoAnswer(String)
  /// The storage refused it for another reason, with its name for it.
  | Rejected { code: String, message: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// A storage of objects. Its operations wait, so other tasks can run meanwhile. Programs use the
/// functions of this module, which perform them.
pub effect Objects {
  fn put(
    key: String,
    bytes: Array[u8],
    about: About,
    only: Condition,
  ) -> Unit does Fail[ObjectError]
  /// At most `count` bytes from the position `from` on, and none if the object ends before. With a
  /// version, it fails with `Changed` if the object has another one.
  fn read(
    key: String,
    from: u64,
    count: usize,
    version: Option[String],
  ) -> Object does Fail[ObjectError]
  fn info(key: String) -> Info does Fail[ObjectError]
  fn delete(key: String) -> Unit does Fail[ObjectError]
  fn list(search: Search) -> Page does Fail[ObjectError]
  fn copy(from: String, to: String, about: Option[About]) -> Unit does Fail[ObjectError]
  fn link(purpose: Purpose, lasting: Duration) -> Link does Fail[ObjectError]
  /// Begins an object in parts. It is there when it is finished.
  fn begin(key: String, about: About) -> Upload does Fail[ObjectError]
  /// Writes one part, or writes it again.
  fn add(upload: Upload, number: usize, bytes: Array[u8]) -> Part does Fail[ObjectError]
  /// The parts that were written, in their order.
  fn parts(upload: Upload) -> Array[Part] does Fail[ObjectError]
  /// Makes the object of these parts.
  fn finish(upload: Upload, parts: Array[Part], only: Condition) -> Unit does Fail[ObjectError]
  /// Removes the parts. Does nothing if there are none any more.
  fn cancel(upload: Upload) -> Unit does Fail[ObjectError]
}
```

```ml
/// What an object is that only has a kind, such as `image/png`.
fn about(kind: String) -> About

/// The `disposition` with which a browser saves an object as a file with this name.
fn save_as(name: String) -> String

/// Writes an object, in place of the one that is there.
fn put(
  key: String,
  bytes: Array[u8],
  about: About,
  only: Condition = Always,
) -> Unit does Objects, Fail[ObjectError]

/// Writes an object whose bytes come in parts, which can be larger than the memory. `body` gets a
/// function that takes the next bytes. They are sent whenever there are `part` of them, at least
/// 5 MiB, and more with every 1000 parts. The object is there when `body` has ended, and if it fails
/// or is stopped, nothing is left of it.
fn put_parts[T, E](
  key: String,
  about: About,
  only: Condition = Always,
  part: usize = 5242880,
  body: fn(fn(Array[u8]) -> Unit does (Objects, Fail[ObjectError], E)) -> T does (
    Objects,
    Fail[ObjectError],
    E,
  ),
) -> T does Objects, Fail[ObjectError], E

/// Writes the file at `path` as an object, in parts if it is large.
fn put_file(
  key: String,
  path: String,
  about: About,
  only: Condition = Always,
) -> Unit does Objects, Files, Fail[ObjectError], Fail[FileError]

/// The object with this key. Fails with `TooLarge` if it has more than `most` bytes, and with
/// `Damaged` if its bytes do not fit its digest.
fn get(key: String, most: usize = 104857600) -> Object does Objects, Fail[ObjectError]

/// Gives `out` the bytes of an object, at most 4 MiB at once, so that it can be larger than the
/// memory. If somebody writes the object meanwhile, it fails with `Changed`. `Damaged` can come after
/// `out` got everything.
fn get_parts[E](
  key: String,
  out: fn(Array[u8]) -> Unit does (Objects, Fail[ObjectError], E),
) -> Unit does Objects, Fail[ObjectError], E

/// Writes an object into the file at `path`. A failure leaves the file as it was.
fn get_file(
  key: String,
  path: String,
) -> Unit does Objects, Files, Fail[ObjectError], Fail[FileError]

/// The bytes of an object as text. Fails with `Invalid` if they are not UTF-8.
fn text(object: local Object) -> String does Fail[ObjectError]

/// What is known about an object, without its bytes.
fn info(key: String) -> Info does Objects, Fail[ObjectError]

/// The same, or `None` if there is none with this key.
fn find(key: String) -> Option[Info] does Objects, Fail[ObjectError]

/// Removes an object. Does nothing if there is none with this key.
fn delete(key: String) -> Unit does Objects, Fail[ObjectError]

/// Copies an object inside the storage, with what is said about it unless there is something new to
/// say.
fn copy(
  from: String,
  to: String,
  about: Option[About] = None,
) -> Unit does Objects, Fail[ObjectError]

/// A search for all objects whose keys start with `prefix`, such as `photos/`, with 1000 in a page.
fn search(prefix: String) -> Search

/// One page of a list, and the search for the next one.
fn page(search: Search) -> Page does Objects, Fail[ObjectError]

/// Calls `visit` with each object, with one page in memory at a time.
fn each[E](
  search: Search,
  visit: fn(Item) -> Unit does (Objects, Fail[ObjectError], E),
) -> Unit does Objects, Fail[ObjectError], E

/// A URL with which anyone can read the object for as long as `lasting` says, at most 7 days. A
/// browser shows it, or saves it under the name `save_as`.
fn download_link(
  key: String,
  lasting: Duration,
  save_as: Option[String] = None,
) -> String does Objects, Fail[ObjectError]

/// A request with which anyone can write this one object, for as long as `lasting` says, at most 7
/// days. The size, if there is one, is exact. Without it, the storage takes any size.
fn upload_link(
  key: String,
  lasting: Duration,
  about: About,
  only: Condition = Always,
  size: Option[u64] = None,
) -> Link does Objects, Fail[ObjectError]

/// A request with which anyone can write the part `number` of an object that `Objects.begin` began.
/// `Objects.parts` gives the parts for `Objects.finish`.
fn part_link(
  upload: Upload,
  number: usize,
  lasting: Duration,
  size: Option[u64] = None,
) -> Link does Objects, Fail[ObjectError]
```

## `std/objects/folder`
An object storage in a folder on the disk, for development: `with folder.keep("data")` handles `Objects` of `std/objects`. Each object is a file at its key, so an editor can open it, and a file that somebody puts there is an object. One program at a time uses a folder.

Works only in native programs (`[PKG-03]`).

```ml
/// Runs `body` with the objects in the folder at `path`, which is made if it is missing. The program
/// answers the links itself, with `links.answer`; without `links` there are none. What is said about
/// the objects, and parts of unfinished ones, are in the folder `.objects` in it.
///
/// A key cannot be a file and a folder: with `a`, there is no `a/b`.
fn keep[T, E](
  path: String,
  links: Option[Links] = None,
  body: fn() -> T does (Objects, E),
) -> T does Files, Async, Clock, E
```

## `std/objects/links`
Links for a storage that has no server of its own, such as `std/objects/folder`: the program makes them itself, and answers those who use them.

Works only in native programs (`[PKG-03]`).

- `Links`, an opaque type. Where the links go, and the secret that shows that this program made them.

```ml
/// Links to `address`, such as `http://localhost:8080/files`, where the program calls `answer`. Who
/// knows `secret` can make links, so it is made of random bytes, at least 16.
fn at(address: String, secret: Array[u8]) -> Links

/// Makes a link that `answer` takes until `lasting` is over.
fn make(links: Links, purpose: Purpose, lasting: Duration) -> Link does Clock

/// Answers a request that somebody sent to a link: gives the object, or writes it. A link that this
/// program did not make, or whose time is over, gets the status 403. The whole object is in memory.
fn answer(links: Links, request: Request) -> Response does Objects, Clock
```

## `std/objects/memory`
An object storage in memory, for tests: `with memory.keep` handles `Objects` of `std/objects` without a server.

Works only in native programs (`[PKG-03]`).

```ml
/// Runs `body` with a storage that is empty at the beginning. Its first object is written at the
/// start of 2026, and each other one a second later. A link has the key in it and leads nowhere: a
/// test that wants to go on as if somebody used an upload link writes the object itself.
fn keep[T, E](body: fn() -> T does (Objects, E)) -> T does E

/// The page of `search` in a list of all objects, for a handler of its own that has such a list in
/// the order of their keys.
fn page_of(items: Array[Item], search: Search) -> Page
```

## `std/objects/requests`
Requests to a server that keeps objects and speaks the protocol of S3: their addresses, their signatures, sending them again, and reading what comes back. `std/objects/server` is what programs use.

Works only in native programs (`[PKG-03]`).

```ml
/// How to reach a bucket on a server. `options` of `std/objects/server` makes them.
pub type Options = {
  /// The address of the server, such as `https://storage.example.com`, without the bucket.
  address: String,
  bucket: String,
  /// Where the keys come from. `given_keys` of `std/objects/server` makes one of two texts.
  keys: Source,
  /// The region that the signatures name. Servers with one region take `us-east-1`.
  region: String,
  /// Whether the bucket is a part of the name of the server, as in `https://photos.example.com`, and
  /// not of the path, as in `https://example.com/photos`.
  bucket_in_name: Bool,
  /// The address for links, if others reach the server by another name than this program does.
  link_address: Option[String],
  /// How often a request is sent before it fails.
  tries: i32,
  /// How long one try can take.
  request_limit: Duration,
}
  deriving (Eq)
// Traits: Eq, Debug

/// The effects of the client.
pub effect Client = AwsKeys, Http, Async, Clock, Random
```

```ml
/// The address of a key, or of the whole bucket for an empty one, with a query.
fn url(
  options: Options,
  address: String,
  key: String,
  query: Array[(String, String)],
) -> String

/// Signs and sends a request, and gives its answer if that has a status below 300 or one of
/// `expected`. A request is sent again after a random wait when no answer came, or one that says
/// that the server has too much to do: all requests of this protocol can be repeated.
fn call(
  options: Options,
  request: Request,
  most: usize,
  expected: Array[u16],
) -> Response does Client, Fail[ObjectError]

/// What an answer with a failure means.
fn refusal(response: Response) -> ObjectError

/// What is said about an object, as headers.
fn headers_of(about: About) -> Array[(String, String)]

/// The version in the header `etag` or an element `ETag`.
fn version_of(etag: String) -> String

/// What the headers of an answer say about an object.
fn info_of(key: String, response: Response, size: u64) -> Info

/// A time that the server gave, or the start of 1970 if it cannot be read.
fn time_of(text: String) -> Time

/// The insides of all elements with this name in XML, which no element with the same name is in.
fn elements(xml: String, name: String) -> Array[String]

/// The text of the first element with this name.
fn element(xml: String, name: String) -> Option[String]

/// A text as it is written inside of XML.
fn escaped(text: String) -> String
```

## `std/objects/server`
An object storage on a server that speaks the protocol of S3, as most of them do, their own or rented ones: `with server.keep(options)` handles `Objects` of `std/objects`.

Works only in native programs (`[PKG-03]`).

```ml
/// Keys that the server gave this program: the name of the key, and the secret.
fn given_keys(id: String, secret: String) -> Source

/// The options for a bucket on the server at `address`, such as `https://storage.example.com`: the
/// bucket in the path, the region `us-east-1`, 4 tries, and a minute for each.
fn options(address: String, bucket: String, keys: Source) -> Options

/// The options that the environment gives: `OBJECTS_ADDRESS`, `OBJECTS_BUCKET`, `OBJECTS_KEY`, and
/// `OBJECTS_SECRET`, and if they are set, `OBJECTS_REGION` and `OBJECTS_LINK_ADDRESS`.
fn options_from_env() -> Options does Env, Fail[ObjectError]

/// Runs `body` with the objects in the bucket that `options` say. Nothing is sent before the first
/// operation.
fn keep[T, E](
  options: Options,
  body: fn() -> T does (Objects, E),
) -> T does Http, Async, Clock, Random, E
```

## `std/option`
Functions of `Option`. `value.is_some()` finds them without an import.

```ml
/// Whether the value is `Some`.
fn is_some[T](option: local Option[T]) -> Bool

/// Whether the value is `None`.
fn is_none[T](option: local Option[T]) -> Bool

/// Changes the value, if there is one.
fn map[A, B, E](option: local Option[A], change: fn(A) -> B does E) -> Option[B] does E

/// Uses `next` to make the next step from the value, if there is one.
fn and_then[A, B, E](
  option: local Option[A],
  next: fn(A) -> Option[B] does E,
) -> Option[B] does E

/// Keeps the value only if `condition` is true.
fn filter[A, E](option: local Option[A], condition: fn(A) -> Bool does E) -> Option[A] does E

/// This option, or `other` if this one is `None`.
fn or[A](option: local Option[A], other: Option[A]) -> Option[A]

/// The value, or `default` if there is none.
fn unwrap_or[A](option: local Option[A], default: A) -> A

/// The value, or what `make` gives if there is none.
fn unwrap_or_else[A, E](option: local Option[A], make: fn() -> A does E) -> A does E

/// The value as `Ok`, or `error` as `Err` if there is none.
fn ok_or[A, E](option: local Option[A], error: E) -> Result[A, E]

/// The value, or fails with `error` if there is none.
fn or_fail[A, E](option: local Option[A], error: E) -> A does Fail[E]

/// An array with the value if there is one, and no elements otherwise.
fn to_array[A](option: local Option[A]) -> Array[A]

/// The value, or stops the program with `message` if there is none.
///
/// Only for a value that can be missing because of a bug. For a value that input can make missing,
/// `unwrap_or` gives a default, and `ok_or` and `or_fail` give an error.
fn expect[A](option: local Option[A], message: local String) -> A

/// This option, or what `make` gives if this one is `None`.
fn or_else[A, E](option: local Option[A], make: fn() -> Option[A] does E) -> Option[A] does E

/// The value as `Ok`, or `make()` as `Err` if there is none.
fn ok_or_else[A, E, X](option: local Option[A], make: fn() -> E does X) -> Result[A, E] does X

/// Removes one layer of `Option`: the inner option if this one is `Some`, and `None` if it is
/// `None`.
fn flatten[T](option: local Option[Option[T]]) -> Option[T]

/// A pair of both values if both are `Some`, and `None` otherwise.
fn zip[A, B](option: local Option[A], other: local Option[B]) -> Option[(A, B)]
```

## `std/packed`
Files that are read when a program is built, and that the program then carries inside itself. Their paths start at the folder of the modules of the package, `src`, and are literals.

```ml
/// The content of a file as text, as in `packed.text("schema.sql")`. A file that is missing or not
/// UTF-8 is an error when the program is built.
///
/// The compiler puts the content of the file in the place of its path.
fn text(path: String) -> String

/// The content of a file as bytes, as in `packed.bytes("logo.png")`. A file that is missing is an
/// error when the program is built. Each call makes the array again, so a top-level `let` keeps it.
///
/// The compiler puts text in the place of the path: one character for each byte, with its number.
fn bytes(path: String) -> Array[u8]
```

## `std/path`
Paths of files as text, with `/` between folders. Nothing here looks at the disk.

```ml
/// `path` inside `folder`. If `path` starts at the root or `folder` is empty, it is `path` alone.
fn join(folder: String, path: String) -> String

/// The path without its last name: `Some("a")` for `a/b`, and `None` for `a` and `/`.
fn parent(path: String) -> Option[String]

/// The last name of the path: `b.txt` for `a/b.txt`, and `""` for `/`.
fn name(path: String) -> String

/// What comes after the last `.` of the name: `Some("gz")` for `a.tar.gz`. `None` for a name without
/// one, and for one that only begins or ends with it, such as `.profile`.
fn extension(path: String) -> Option[String]

/// The path without `.`, `//`, and a `/` at its end, and without `..` where a name comes before it.
/// `.` if nothing is left. Only the text is read, so it is wrong if the name before a `..` is a link.
fn normalize(path: String) -> String

/// The way from `folder` to `path`: `../c` for `a/c` from `a/b`. `None` if only one of them starts
/// at the root, or if `folder` goes up further than `path`, so that the way has a name that the
/// text does not say.
fn relative(path: String, folder: String) -> Option[String]
```

## `std/postgres`
Postgres as an effect: queries whose values are always parameters, rows as records, transactions, and migrations.

Works only in native programs (`[PKG-03]`).

- `Query`, an opaque type. A statement and its values, which go to the server apart from its text. `sql` makes one. Traits: `Eq`, `Debug`, `ToPart`.
- `Rows`, an opaque type. The answer of the server to a statement. Traits: `Eq`, `Debug`.
- `Row`, an opaque type. One row of an answer. Traits: `Eq`, `Debug`.
- `Transaction`, an opaque type. A transaction that has begun. `Database.finish` ends its use.
- `Pool`, an opaque type. Connections to a server. `Postgres.close` ends their use.

```ml
/// A value of Postgres, as it goes to the server and comes back.
pub type Value =
  | Null
  | Flag(Bool)
  /// `int2`, `int4`, `int8`, or `oid`.
  | Whole(i64)
  /// `float4` or `float8`.
  | Float(f64)
  /// The digits of a `numeric`.
  | Exact(String)
  | Text(String)
  /// `timestamptz`.
  | Moment(Time)
  | Id(Uuid)
  /// The text of a `json` or `jsonb`.
  | Document(String)
  /// `bytea`.
  | Bytes(Array[u8])
  /// An array.
  | Items(Array[Value])
  /// A value of a type that this module does not read. A cast in the query makes it one that it
  /// does, as in `day::text`.
  | Unread
  /// `date`.
  | Day(Date)
  /// `time`.
  | Hours(TimeOfDay)
  /// `timestamp`, which has no time zone.
  | Shown { date: Date, time: TimeOfDay }
  deriving (Eq, Debug)
// Traits: Eq, Debug, ToPart

/// What a `${}` of `sql` stands for: a value, or a piece of a query.
pub type Part =
  | Single(Value)
  | Piece(Query)
// Traits: Eq, Debug

/// Types whose values can stand in a `${}` of `sql`.
pub trait ToPart {
  /// The part that `self` stands for.
  fn to_part(self) -> Part

  /// The part that an array of the type stands for: one value, which is an array of Postgres.
  fn array_to_part(items: Array[Self]) -> Part {
    Single(Items(items.map(fn(item) item.to_part().single())))
  }
}

/// A value in a row, and the name of its type in Postgres, such as `int4` or `text[]`.
pub type Cell = { value: Value, kind: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Types whose values can be read from a column. A failure says why, such as
/// `` `i32` cannot be read from `text` ``.
pub trait FromColumn {
  /// Reads a value of this type.
  fn from_column(cell: Cell) -> Self does Fail[String]

  /// Reads an array of values of this type, which is an array of Postgres.
  fn array_from_column(cell: Cell) -> Array[Self] does Fail[String] {
    let kind = cell.kind.strip_suffix("[]").unwrap_or(cell.kind)
    match cell.value {
      Items(items) => items.map(fn(value) Self.from_column(Cell { value, kind }))
      _ => unfit(cell, "an array")
    }
  }
}

/// The name of a column of an answer, and the name of its type in Postgres.
pub type Column = { name: String, kind: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The rule that a change broke.
pub type Constraint =
  /// `unique` or `primary key`.
  | Unique
  | ForeignKey
  | Check
  | NotNull
  | Exclusion
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why Postgres did not do what was asked.
pub type DatabaseError =
  /// No connection could be opened, with the reason.
  | NotConnected(String)
  /// The connection was lost. Whether the last statement had an effect is not known.
  | ConnectionLost(String)
  /// A time limit ran out: that of `Options`, or one of the server.
  | TimedOut(String)
  /// A change broke a rule of a table. `name` is the name of the constraint, or of the column for
  /// `NotNull`.
  | Violated { constraint: Constraint, name: String, table: String, message: String }
  /// Another transaction came in between, or two waited for each other. The same transaction can
  /// succeed when it runs again.
  | Conflict(String)
  /// The server refused the statement for another reason, with the code of Postgres (SQLSTATE).
  | Rejected { code: String, message: String }
  /// A value does not fit the place in the statement where it stands.
  | BadValue(String)
  /// A column cannot be read as the type of its field, or is not there.
  | BadColumn { column: String, problem: String }
  /// `one` or `value` found no row.
  | NoRow
  /// `one`, `maybe`, or `value` found this many rows.
  | ManyRows(usize)
  /// The migrations that were applied are not the first ones of the list.
  | BadMigration { name: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What a transaction sees of others that run at the same time.
pub type Isolation =
  /// What the database is set to, which is `read committed` unless somebody changed it.
  | AsSet
  /// The data as it was when the transaction began.
  | RepeatableRead
  /// As if the transactions ran one after the other. A transaction for which that is not possible
  /// fails with `Conflict`.
  | Serializable
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A database. Its operations wait, so other tasks can run meanwhile. Programs use the functions
/// of this module, which perform them.
pub effect Database {
  /// Runs a statement inside a transaction, or on its own.
  fn run(within: Option[Transaction], query: Query) -> Rows does Fail[DatabaseError]
  /// Begins a transaction, or a part of `within` that can be taken back alone.
  fn begin(
    within: Option[Transaction],
    isolation: Isolation,
  ) -> Transaction does Fail[DatabaseError]
  /// Keeps the changes of a transaction.
  fn commit(transaction: Transaction) -> Unit does Fail[DatabaseError]
  /// Ends the use of a transaction, and takes its changes back if it was not committed. It does
  /// not wait.
  fn finish(transaction: Transaction) -> Unit
}

/// How to reach a database, and how much of it to use.
pub type Options = {
  /// The address, such as `postgres://user:password@host:5432/name`. The connection is encrypted
  /// and the certificate of the server checked, unless the address ends with `?sslmode=disable`.
  url: String,
  /// The largest number of connections that are open at the same time.
  connections: usize,
  /// How long to wait for a connection.
  wait: Duration,
  /// How long one statement can take.
  limit: Duration,
}
// Traits: Eq, Debug

/// The client of Postgres, which only the native target has. `connect` performs its operations.
pub effect Postgres {
  /// Opens a first connection, so that a wrong address or password is a failure at once.
  fn open(options: Options) -> Pool does Fail[DatabaseError]
  /// Like `Database.run`.
  fn run(
    pool: local Pool,
    within: Option[Transaction],
    query: Query,
  ) -> Rows does Fail[DatabaseError]
  /// Like `Database.begin`.
  fn begin(
    pool: local Pool,
    within: Option[Transaction],
    isolation: Isolation,
  ) -> Transaction does Fail[DatabaseError]
  /// Like `Database.commit`.
  fn commit(transaction: Transaction) -> Unit does Fail[DatabaseError]
  /// Like `Database.finish`.
  fn finish(transaction: Transaction) -> Unit
  /// Closes the connections.
  fn close(pool: Pool) -> Unit
}

/// Types that a whole row can be read as. `deriving (FromRow)` writes it for a record: each field
/// is read from the column with its name.
pub trait FromRow {
  /// Reads a value of this type.
  fn from_row(row: Row) -> Self does Fail[DatabaseError]
}

/// A change of the tables, with a name that no other one in its list has.
pub type Migration = { name: String, statements: Array[Query] }
```

```ml
/// Makes a query of a template such as `sql"select name from users where id = ${id}"`. A value
/// becomes a parameter, and never a part of the text. A query in a `${}` becomes a piece of the
/// new one, with its own values.
fn sql(text: Array[String], parts: Array[Part]) -> Query

/// Makes a part of what stands in a `${}` of `sql`.
fn embed[T: ToPart](value: T) -> Part

/// The text of a query for the server, with `$1` for its first value.
fn text(query: local Query) -> String

/// The values of a query, in order.
fn values(query: local Query) -> Array[Value]

/// The pieces with `between` between them, as in `join(conditions, sql" and ")`.
fn join(pieces: Array[Query], between: Query) -> Query

/// The name of a table, a column, or something else as a piece of a query, in quotes, so that
/// any text is only a name.
fn name(name: local String) -> Query

/// Fails because a value cannot be read as the type `wanted`.
fn unfit[T](cell: local Cell, wanted: local String) -> T does Fail[String]

/// Makes an answer with rows, for an own handler of `Database`. Each row has a value for each
/// column.
fn rows(columns: Array[Column], rows: Array[Array[Value]]) -> Rows

/// Makes the answer of a statement that changed `count` rows, for an own handler of `Database`.
fn changed(count: usize) -> Rows

/// Makes a transaction from a number, so an own handler of `Database` can return one.
fn transaction_of(number: i64) -> Transaction

/// The number of a transaction, which the handler of `Database` gave it.
fn number(transaction: local Transaction) -> i64

/// The options for an address: at most 10 connections, 10 seconds to wait for one, and 30 seconds
/// for a statement.
fn options(url: String) -> Options

/// Connects to the database at `url`, runs `body` with it, and closes the connections however
/// `body` ends.
fn connect[T, E](
  url: String,
  body: fn() -> T does (Database, E),
) -> T does Postgres, Fail[DatabaseError], E

/// `connect` with options.
fn connect_with[T, E](
  options: Options,
  body: fn() -> T does (Database, E),
) -> T does Postgres, Fail[DatabaseError], E

/// Runs `body` with a database that is only a function from a statement to its answer, for tests.
/// Transactions do nothing.
fn answered[T, E](
  answer: kept fn(Query) -> Rows does (Fail[DatabaseError], E),
  body: fn() -> T does (Database, E),
) -> T does E

/// Runs `body` as one transaction: its changes are kept together when it ends, and taken back if
/// it fails, panics, or is cancelled. Inside another transaction, only the changes of `body` are
/// taken back.
fn transaction[T, E](
  body: fn() -> T does (Database, E),
) -> T does Database, Fail[DatabaseError], E

/// `transaction` with a level. Only the outermost transaction can have one.
fn transaction_at[T, E](
  isolation: Isolation,
  body: fn() -> T does (Database, E),
) -> T does Database, Fail[DatabaseError], E

/// Reads the column `name` of a row. Fails with `BadColumn` if there is none, or more than one.
fn column[T: FromColumn](row: local Row, name: local String) -> T does Fail[DatabaseError]

/// Runs a query and reads each row of its answer.
fn query[T: FromRow](query: Query) -> Array[T] does Database, Fail[DatabaseError]

/// Runs a query whose answer is one row. Fails with `NoRow` or `ManyRows` if it is not.
fn one[T: FromRow](query: Query) -> T does Database, Fail[DatabaseError]

/// Runs a query whose answer is one row or none. Fails with `ManyRows` if it is not.
fn maybe[T: FromRow](query: Query) -> Option[T] does Database, Fail[DatabaseError]

/// Runs a query whose answer has one column, and reads it for each row.
fn column_of[T: FromColumn](query: Query) -> Array[T] does Database, Fail[DatabaseError]

/// Runs a query whose answer is one value, as in `postgres.value(sql"select count(*) from orders")`.
fn value[T: FromColumn](query: Query) -> T does Database, Fail[DatabaseError]

/// Runs a statement and gives the number of rows that it changed, or found.
fn execute(query: Query) -> usize does Database, Fail[DatabaseError]

/// Applies the migrations that the database does not have yet, in order and in one transaction,
/// and gives their names. Programs that start at the same time wait for each other. The table
/// `asterion_migrations` remembers the applied ones. Fails with `BadMigration` if they are not
/// the first ones of the list, or if a statement of one has changed since.
fn migrate(migrations: Array[Migration]) -> Array[String] does Database, Fail[DatabaseError]
```

## `std/proto`
Protocol Buffers: messages as records, and as the bytes that programs in other languages read. `asterion proto` makes the records, and what is needed here for them, from `.proto` files.

- `Unknown`, an opaque type. The fields of a message that the program does not know, because it was built with an older `.proto` file than whoever sent the message. Traits: `Eq`, `Debug`.
- `Kind[T]`, an opaque type. How the values of a type go into a field and come back. Each type of a `.proto` file has one, such as `proto.sint32`. Traits: `Eq`, `Debug`.
- `Fields`, an opaque type. The fields in the bytes of a message, which `from_fields` reads.

```ml
/// Why bytes or JSON are not the message that the program reads.
pub type ProtoError = wire.ProtoError
// Traits: Eq, Display, Debug

/// A field of a message in its bytes.
pub type Field = wire.Field
// Traits: Eq, Debug

/// A `.proto` file, with what it says about its messages.
pub type File = schema.File
// Traits: Debug

/// A message of a `.proto` file. `asterion proto` writes the implementation.
pub trait Message {
  /// Its whole name, such as `shop.v1.Order`.
  fn full_name() -> String
  /// The `.proto` file that has it.
  fn file() -> File
  /// The message without anything in it: zeros, empty texts, and `None`. So
  /// `{ Order.empty() with id: 7 }` still compiles when the message gets another field.
  fn empty() -> Self
  fn to_fields(self) -> Array[Field]
  fn from_fields(read: Fields) -> Self does Fail[ProtoError]
}

/// An `enum` of a `.proto` file. `asterion proto` writes the implementation.
pub trait Enumeration {
  fn number(self) -> i32
  fn from_number(number: i32) -> Self
}
```

```ml
/// Reads what `asterion proto` writes about a `.proto` file: a `FileDescriptorProto` in base64. It
/// panics for another text.
fn file(text: String, imports: Array[File]) -> File

/// The bytes of a message.
fn encode[T: Message](message: T) -> Array[u8]

/// The message in bytes. Fields that the program does not know stay in the message, in the field
/// `unknown`, and `encode` writes them again.
fn decode[T: Message](bytes: local Array[u8]) -> T does Fail[ProtoError]

/// No unknown fields.
fn no_unknown() -> Unknown

/// The kind of an `enum`.
fn enumeration[T: Enumeration]() -> Kind[T]

/// The kind of a message.
fn message[T: Message]() -> Kind[T]

/// The kind of a message in the old form of `proto2` that is called a group.
fn group[T: Message]() -> Kind[T]

/// All fields of a message, from those of each field, and the unknown ones at the end.
fn fields(known: Array[Array[Field]], unknown: Unknown) -> Array[Field]

/// A field that is left out when it has the value that it has without being there.
fn one[T](number: u32, kind: Kind[T], value: T) -> Array[Field]

/// A field that is always written, such as the one of a `oneof` that a message has.
fn always[T](number: u32, kind: Kind[T], value: T) -> Array[Field]

/// A field that says whether it is there.
fn optional[T](number: u32, kind: Kind[T], value: Option[T]) -> Array[Field]

/// A `repeated` field, each value for itself.
fn repeated[T](number: u32, kind: Kind[T], values: Array[T]) -> Array[Field]

/// A `repeated` field of numbers, all together.
fn packed[T](number: u32, kind: Kind[T], values: Array[T]) -> Array[Field]

/// A `map` field.
fn map[K, V](number: u32, key: Kind[K], value: Kind[V], entries: Map[K, V]) -> Array[Field]

/// Fields, to read them as `from_fields` does.
fn fields_of(all: Array[Field]) -> Fields

/// The field `number`, if it is there. If it is there several times, the last one counts, and
/// messages become one, as the rules of Protocol Buffers say.
fn read_optional[T](
  fields: Fields,
  number: u32,
  kind: Kind[T],
) -> Option[T] does Fail[ProtoError]

/// The field `number`, or what it is without being there.
fn read_one[T](fields: Fields, number: u32, kind: Kind[T]) -> T does Fail[ProtoError]

/// The field `number`, which has to be there.
fn read_required[T](fields: Fields, number: u32, kind: Kind[T]) -> T does Fail[ProtoError]

/// The values of a `repeated` field, together or each for itself.
fn read_repeated[T](
  fields: Fields,
  number: u32,
  kind: Kind[T],
) -> Array[T] does Fail[ProtoError]

/// The entries of a `map` field.
fn read_map[K: Ord, V](
  fields: Fields,
  number: u32,
  key: Kind[K],
  value: Kind[V],
) -> Map[K, V] does Fail[ProtoError]

/// Which of the fields of a `oneof` is there: the last one, or 0 for none.
fn read_which(fields: Fields, numbers: Array[u32]) -> u32

/// The fields with other numbers than these.
fn read_unknown(fields: Fields, known: Array[u32]) -> Unknown
```

## `std/proto/json`
Messages of Protocol Buffers as JSON, in the form that `proto3` says, which programs in other languages read. It comes from what the `.proto` file says, so every message has it.

```ml
/// The message as JSON. Its fields have the names of the `.proto` file with a capital letter where
/// a `_` was, and fields that are empty are left out.
fn to_json[T: Message](message: T) -> Json

/// The message as the text of JSON.
fn to_text[T: Message](message: T) -> String

/// The message in JSON. Fails with the place of a field that the message does not have, or whose
/// value does not fit.
fn from_json[T: Message](json: Json) -> T does Fail[ProtoError]

/// The message in the text of JSON.
fn from_text[T: Message](text: local String) -> T does Fail[ProtoError]
```

## `std/proto/known`
The messages of `google/protobuf` that `.proto` files import: moments, lengths of time, any message, and JSON. `cargo xtask codegen` makes its first part from the `.proto` files in `compiler/crates/asterion-proto/protos/`.

```ml
/// Any message, with the name of its type. `known.any` makes one, and `unpacked` reads it.
pub type Any = {
  /// The name of the type after the last `/`, such as `type.googleapis.com/shop.v1.Order`.
  type_url: String,
  /// The bytes of the message.
  value: Array[u8],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A length of time, also one below zero. `span` makes a `Duration` of `std/clock` from it, and `known.duration` goes back.
pub type Duration = {
  seconds: i64,
  /// The billionths of a second, with the same sign as the seconds.
  nanos: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Ord, Add, Display, Debug

/// A message without anything in it.
pub type Empty = {
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// Names of fields, such as those that a request changes.
pub type FieldMask = {
  /// Each with dots between the names, such as `customer.name`.
  paths: Array[String],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON object. `to_json` and `from_json` of `std/proto/json` go between it and `Json`.
pub type Struct = {
  fields: Map[String, Value],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON value.
pub type Value = {
  kind: Option[ValueKind],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug, ToPart

/// What `kind` of `Value` can be.
pub type ValueKind =
  | NullValue(NullValue)
  | NumberValue(f64)
  | StringValue(String)
  | BoolValue(Bool)
  | StructValue(Struct)
  | ListValue(ListValue)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A JSON list.
pub type ListValue = {
  values: Array[Value],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The `null` of JSON.
pub type NullValue =
  | NullValue
  /// A number that this program does not know.
  | Other(i32)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A moment. `time` makes a `Time` of `std/clock` from it, and `known.timestamp` goes back.
pub type Timestamp = {
  /// The seconds since the start of 1970 in UTC.
  seconds: i64,
  /// The billionths of a second after them, never below zero.
  nanos: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `double` that can be missing. Newer `.proto` files say `optional` instead.
pub type DoubleValue = {
  value: f64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `float` that can be missing. Newer `.proto` files say `optional` instead.
pub type FloatValue = {
  value: f32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `int64` that can be missing. Newer `.proto` files say `optional` instead.
pub type Int64Value = {
  value: i64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `uint64` that can be missing. Newer `.proto` files say `optional` instead.
pub type UInt64Value = {
  value: u64,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `int32` that can be missing. Newer `.proto` files say `optional` instead.
pub type Int32Value = {
  value: i32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `uint32` that can be missing. Newer `.proto` files say `optional` instead.
pub type UInt32Value = {
  value: u32,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `bool` that can be missing. Newer `.proto` files say `optional` instead.
pub type BoolValue = {
  value: Bool,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `string` that can be missing. Newer `.proto` files say `optional` instead.
pub type StringValue = {
  value: String,
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A `bytes` that can be missing. Newer `.proto` files say `optional` instead.
pub type BytesValue = {
  value: Array[u8],
  /// The fields that the program does not know.
  unknown: proto.Unknown,
} deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The moment as a `Time`, which has no less than thousandths of a second.
fn time(timestamp: local Timestamp) -> Time

/// A `Time` as a message.
fn timestamp(time: local Time) -> Timestamp

/// The length of time as a `Duration` of `std/clock`, which has thousandths of a second and nothing
/// below zero.
fn span(duration: local Duration) -> clock.Duration

/// A `Duration` of `std/clock` as a message.
fn duration(span: local clock.Duration) -> Duration

/// A message with the name of its type.
fn any[T: proto.Message](message: T) -> Any

/// The whole name of the type of a message.
fn type_name(any: local Any) -> String

/// The message inside, or `None` if it is one of another type. Fails if its bytes are broken.
fn unpacked[T: proto.Message](any: local Any) -> Option[T] does Fail[proto.ProtoError]
```

## `std/proto/schema`
What a `.proto` file says about its messages, for what works with every message: JSON, and the service of gRPC that tells tools which messages there are. `asterion proto` writes a `File` into each module that it makes.

- `File`, an opaque type. A `.proto` file. Traits: `Debug`.

```ml
/// What a message has.
pub type Shape = {
  fields: Array[FieldShape],
  /// Whether it is the entry of a `map`, with a key and a value.
  is_entry: Bool,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// A field of a message.
pub type FieldShape = {
  name: String,
  /// Its name in JSON, such as `unitPrice` for `unit_price`.
  json_name: String,
  number: u32,
  is_repeated: Bool,
  /// Its place in the list of the `oneof`s of the message, if it is in one.
  choice: Option[u64],
  holds: Holds,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// The type of a field.
pub type Holds =
  /// A type such as `sint32`, with the name that `.proto` files have for it.
  | Plain(String)
  /// A message with this whole name.
  | Inside(String)
  /// A message in the old form of a group.
  | InGroup(String)
  /// An `enum` with this whole name.
  | Named(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// Reads the description of a file: a `FileDescriptorProto` in base64. It panics if the text is
/// something else, because only `asterion proto` writes it.
fn file(text: String, imports: Array[File]) -> File

/// The path of the file, such as `shop/v1/orders.proto`.
fn path(file: local File) -> String

/// The description of the file: a `FileDescriptorProto`.
fn description(file: local File) -> Array[u8]

/// The files that this one imports.
fn imports(file: local File) -> Array[File]

/// The whole names of the services in the file.
fn services(file: local File) -> Array[String]

/// Whether the file itself has a message, an `enum`, or a service with this whole name, or a part
/// of one, such as a method of a service.
fn declares(file: local File, name: local String) -> Bool

/// The message with this whole name, in the file or in one that it imports.
fn message(file: local File, name: local String) -> Option[Shape]

/// The names of the numbers of the `enum` with this whole name.
fn names(file: local File, name: local String) -> Option[Array[(i32, String)]]
```

## `std/proto/special`
The parts of the JSON of Protocol Buffers that need no description of a message: the values of plain types, and the messages of `google/protobuf` that have a JSON of their own. Programs use `std/proto/json` instead.

```ml
/// Whether the JSON of a message is something else than an object with its fields.
fn is_special(name: local String) -> Bool

/// The JSON of a value of a plain type.
fn plain_written(kind: String, value: Wire) -> Json

/// The value of a plain type in JSON.
fn plain_read(kind: String, json: Json) -> Wire does Fail[ProtoError]

/// The JSON of a message that is a text or a plain value there.
fn written(name: String, fields: Array[Field]) -> Option[Json]

/// The fields of a message whose JSON is a text or a plain value.
fn read(name: String, json: Json) -> Option[Array[Field]] does Fail[ProtoError]
```

## `std/proto/wire`
The bytes of Protocol Buffers: fields with numbers, before anything says what they mean. Programs use `std/proto` instead.

```ml
/// Why bytes or JSON are not the message that the program reads.
pub type ProtoError = {
  /// Where in the JSON the problem is, such as `items[3].price`, or nothing.
  place: String,
  problem: String,
} deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// The value of a field in the form that it has in the bytes.
pub type Wire =
  | Varint(u64)
  | Fixed64(u64)
  | Fixed32(u32)
  | Bytes(Array[u8])
  | Group(Array[Field])
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A field of a message in its bytes.
pub type Field = { number: u32, value: Wire } deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// How deep messages can be inside of each other: 100, as in the libraries of others.
fn deepest() -> u32

/// How many fields the bytes of one message can have: a million. A field without anything in it is
/// two bytes, and many times that in the memory.
fn most_fields() -> usize

/// Fails because bytes are not a message.
fn broken[T](problem: String) -> T does Fail[ProtoError]

/// The bytes of fields, one after the other.
fn join(fields: Array[Field]) -> Array[u8]

/// The bytes of values one after the other without their numbers, as those of a packed field.
fn pack(values: Array[Wire]) -> Array[u8]

/// The fields in the bytes of a message.
fn split(bytes: local Array[u8]) -> Array[Field] does Fail[ProtoError]

/// Fails because messages are too deep inside of each other.
fn too_deep[T]() -> T does Fail[ProtoError]

/// The values in the bytes of a packed field, whose numbers have the form `code`.
fn unpack(bytes: local Array[u8], code: u32) -> Array[Wire] does Fail[ProtoError]
```

## `std/random`
Random values.

```ml
/// Secure random numbers.
pub effect Random {
  /// Bytes from the secure source of the system. Each byte has every value with the same chance.
  fn bytes(count: usize) -> Array[u8]
}
```

```ml
/// A number from `low` to `high`, both included, each with the same chance. Panics if `low` is
/// larger than `high`; `checked_between` gives `None` instead.
fn between(low: i32, high: i32) -> i32 does Random

/// `between`, or `None` if `low` is larger than `high`.
fn checked_between(low: i32, high: i32) -> Option[i32] does Random

/// A number that is at least 0 and less than 1.
fn float() -> f64 does Random

/// One of the elements, each with the same chance. `None` for an empty array.
fn pick[T](items: local Array[T]) -> Option[T] does Random

/// Text with `length` characters, each one picked from `characters`. Panics if `characters` is
/// empty; `checked_text` gives `None` instead.
fn text(length: usize, characters: local String) -> String does Random

/// `text`, or `None` if `characters` is empty.
fn checked_text(length: usize, characters: local String) -> Option[String] does Random
```

## `std/regex`
Regular expressions with the syntax of the Rust crate `regex`. In a browser only the simple part that means the same there works; another pattern says that only the native target has it.

- `Pattern`, an opaque type. A pattern that a program can match against text. `regex"..."` makes one from text, and `compile` from a value. Traits: `Eq`, `Debug`.

```ml
/// Why a pattern is not a regular expression.
pub type RegexError = { pattern: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// A part of text that a pattern matched, with its position counted in characters as `String.take`
/// and `String.skip` count them.
pub type Match = { start: usize, end: usize, text: String }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// One capture group of a match, with its name if it has one, and no match if the group did not
/// take part.
pub type Group = { name: Option[String], capture: Option[Match] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// The whole match and its capture groups.
pub type Captures = { whole: Match, groups: Array[Group] }
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The pattern in `text`, or a failure that says what is wrong with it.
fn compile(text: String) -> Pattern does Fail[RegexError]

/// The pattern in a template such as `regex"[a-z]+"`. Values in `${}` are put into the pattern as
/// written. A pattern that is wrong stops the program.
fn regex(fragments: Array[String], values: Array[String]) -> Pattern

/// The text of a pattern, for messages and tests.
fn text(pattern: local Pattern) -> String

/// The first match of a pattern in text, or `None`.
fn find(pattern: local Pattern, text: String) -> Option[Match]

/// Every match of a pattern in text, from the left, without overlaps.
fn find_all(pattern: local Pattern, text: String) -> Array[Match]

/// Whether a pattern matches a part of text.
fn is_match(pattern: local Pattern, text: String) -> Bool

/// The first match of a pattern in text and its capture groups, or `None`.
fn captures(pattern: local Pattern, text: String) -> Option[Captures]

/// The capture group with the name `name`, or `None` if there is none or it did not take part.
fn named(captures: local Captures, name: local String) -> Option[Match]

/// Replaces each match of a pattern by the text that `change` gives for it.
fn replace(pattern: local Pattern, text: String, change: fn(Match) -> String) -> String

/// The pieces of text around the matches of a pattern, from the left.
fn split(pattern: local Pattern, text: String) -> Array[String]
```

## `std/remote`
Calls to the operations of an effect from another program, over HTTP with JSON (PRG-20).  The effect is the API. A package that both programs use declares it, a sum type with one variant for each operation, a handler that turns each operation into a call, and a function that turns a call back into the operation. This module does the rest: the requests, the answers, and the problems of the way between the two programs.

- `Stream[T]`, an opaque type. Values of type `T` that come one after another, the result of an operation that gives many values over time (PRG-24). The service makes one from a channel with `stream`, and the caller reads it with `next`. Traits: `Debug`.
- `Live[C]`, an opaque type. What a page that shows a value and listens to its changes knows about their versions, so that an answer that was made before a change cannot hide it, whichever comes first. Traits: `Eq`, `Debug`.

```ml
/// Where a service answers the calls of an API, and the version of the API. Both programs use the
/// same value, from the package that declares the effect.
pub type Api = {
  /// The start of the path of every call, such as `/api/notes`.
  path: String,
  /// A text that changes when the effect changes in a way that older callers cannot use.
  version: String,
} deriving (Eq, Debug)
// Traits: Eq, Debug

/// What the code of the service gave for one call: the result of the operation, the failure that
/// its type declares (EFF-44), or the values of an operation that gives a `Stream` (PRG-24).
pub type Answer =
  | Value(Json)
  | Refusal(Json)
  | Values(Stream[Json])
  deriving (Debug)
// Traits: Eq, Debug

/// What a page heard on a stream that it opened, as `follow` reads it and `listen` turns it into a
/// message.
pub type Event =
  /// The service answered: with status 200 and `text/event-stream` the stream is open, and
  /// otherwise this is the whole answer that refused the call.
  | Answered(Response)
  /// The data of the next event, which is one value in JSON.
  | Data(String)
  /// The service ended the stream.
  | End
  /// The request failed, or the connection broke.
  | Broken(HttpError)
  /// An event could not be read, and nothing more comes: it was longer than a stream may send,
  /// 1 MiB, or the body ended in the middle of it. The text says which.
  | Garbled(String)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What a page learns about a stream that it listens to.
pub type Heard[T] =
  /// The service took the call. What happens from now on comes through the stream.
  | Opened
  /// The next value.
  | Next(T)
  /// The service ended the stream.
  | Ended
  /// The stream did not open, or it broke. Nothing more comes.
  | Lost(CallProblem)
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a call gave no result that the caller can use. The failures that an operation declares are
/// not here: they are part of its result.
pub type CallProblem =
  /// No answer came, as when the service is not running. The text says why.
  | Unreachable(String)
  /// The caller and the service were built with different versions of the API.
  | OtherVersion { caller: String, service: String }
  /// The service does not let this caller make the call. The text is the reason that it gave.
  | Denied(String)
  /// The function that checks an opaque type (MOD-21) refused a value of the arguments. `at` is
  /// its place, starting with the name of the parameter, such as `["input", "title"]`, and
  /// `reason` the text of the error of the function.
  | Invalid { at: Array[String], reason: String }
  /// The service did not accept the call for another reason, or failed while it answered it.
  | Refused { status: u16, message: String }
  /// The answer is not the result that the operation gives.
  | Unreadable(String)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// Why a call of a page gave no result: a problem of the call itself, or the failure `X` that the
/// operation declares. For an operation that declares none, `X` is `Never` (PRG-23).
pub type Problem[X] =
  /// The call itself did not work: it did not get through, the service did not take it or one of
  /// its values, or its answer could not be read.
  | OnTheWay(CallProblem)
  /// The operation failed, for the reason that it declares with `Fail[X]`.
  | Failed(X)
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What the service knows about the caller of the call that it answers. `answer` handles it around
/// each call, so the API itself says nothing about HTTP.
pub effect Caller {
  /// The first value of the header `name` of the request, without regard to case.
  fn header(name: String) -> Option[String]
  /// Ends the call with the answer that the caller may not make it, with the reason.
  fn deny(reason: String) -> Never
}

/// The calls of an API. `deriving (Remote)` implements it for the type of the calls, which tells
/// `answer` the calls of an operation that gives a `Stream` before the code of the service runs,
/// and which operations only read.
pub trait Call {
  /// Whether the operation of the call gives a `Stream` (PRG-24).
  fn gives_stream(local self) -> Bool { false }
  /// Whether the operation with this name on the way only reads, so that it is sent with `GET`
  /// (PRG-21).
  fn reads(operation: String) -> Bool { false }
}

/// A call that `exchange` found in the body that it was given.
pub type Sent[C] = { call: C }

/// A value with the version of the service when it was made: the number of changes that the
/// service had made then, so that each change has the version one higher than the one before. A
/// page that loads a value and listens to its changes puts them together with `Live`, because the
/// answer and the changes come on two connections (PRG-24).
pub type Versioned[T] = { version: u64, value: T } deriving (Eq, Debug, Codec)
// Traits: Eq, Debug, Encode, Decode

/// What a page does with a value that it loaded.
pub type Load[C] =
  /// Show the value, and then apply these changes to it, which came after it was made.
  | Fresh(Array[C])
  /// Keep what the page shows: the value is older than it, or misses changes that the stream did
  /// not give, as a value that was made before the stream opened. A newer value comes.
  | Stale
  deriving (Eq, Debug)
// Traits: Eq, Debug
```

```ml
/// The value of the cookie `name` that the browser of the caller sent, such as one that says who is
/// signed in.
fn cookie(name: local String) -> Option[String] does Caller

/// The answer with the result of an operation that cannot fail.
fn reply[T: Encode](value: T) -> Answer

/// The answer with the result of `body`, or with the failure that it raised.
fn reply_failing[T: Encode, X: Encode, E](body: fn() -> T does (Fail[X], E)) -> Answer does E

/// The result in the answer to an operation that cannot fail.
fn value[T: Decode](answer: Answer) -> T does Fail[CallProblem]

/// The result or the failure in the answer to an operation that can fail.
fn outcome[T: Decode, X: Decode](answer: Answer) -> Result[T, X] does Fail[CallProblem]

/// The stream of the values of a channel, for the handler of an operation that gives a `Stream`.
/// The stream ends when the channel is closed and empty. When the caller goes away, the channel is
/// closed, so a task that sends to it gets `Closed`, and a subscription of a `Publisher` ends.
fn stream[T](channel: Channel[T]) -> Stream[T]

/// The answer with the values of `stream`, for an operation that gives a `Stream`.
fn reply_stream[T: Encode](stream: Stream[T]) -> Answer

/// The stream in the answer to an operation that gives a `Stream`.
fn values[T: Decode](answer: Answer) -> Stream[T] does Fail[CallProblem]

/// The next value of `stream`, after waiting for it, or `None` once the service has ended the
/// stream. Raises `Unreachable` when the connection breaks, and `Unreadable` for a value that is
/// not one of the stream.
fn next[T](stream: Stream[T]) -> Option[T] does Http, Async, Fail[CallProblem]

/// Ends the use of `stream` before its end, so the service sees the caller go away. Using it
/// afterwards, or closing it twice, is a panic for a stream of a response.
fn close[T](stream: Stream[T]) -> Unit does Http, Async

/// Nothing known: the next value that is loaded is shown, and the changes until then wait for it.
/// A page starts with it, and starts again with it when its stream opens, ends, or breaks, because
/// a service that started again counts its versions from the start.
fn live[C]() -> Live[C]

/// The changes that the page applies now for `change` of the stream: none if what it shows has the
/// change already, and none before the first value or after a change that did not come, because
/// the change then waits for a value that has those.
fn changed[C](live: Live[C], change: Versioned[C]) -> (Live[C], Array[C])

/// What the page does with a value that was loaded at `version`: show it with the changes that
/// came after it, or keep what it shows.
fn loaded[C](live: Live[C], version: u64) -> (Live[C], Load[C])

/// Whether a value made at `version` is as new as what the page shows, as for a value that is
/// loaded apart from the one that the changes change.
fn is_current[C](live: Live[C], version: u64) -> Bool

/// The request for `call` to the service at `address`: `POST <address><path>/<operation>` with the
/// arguments as a JSON object, or `GET` with each argument in the query for an operation that only
/// reads. `address` is empty for a page that calls the service it came from.
fn request[C: Encode + Call](api: Api, address: String, call: C) -> Request

/// The answer of a service of `api` to `request` when its own call of another service did not
/// work, as when `at` failed with `cause`: status 503, and `{"problem": "<text>"}`, which `read`
/// gives to its caller as `Refused { status: 503, message }`, with the headers that every answer
/// of the service has. So one service that cannot be reached costs one request, and the service
/// goes on.
fn unavailable(api: Api, request: Request, cause: CallProblem) -> Response

/// The call that `request` asks for, if it is a call of `api` that the service would accept.
fn call_of[C: Decode + Call](api: Api, request: Request) -> Option[C]

/// The header `request-id` of a request or a response, which a page sends with each call so that a
/// problem that a person reports can be found in the log of the service. `None` without one, or
/// for one that has more than 64 characters or others than letters of English, digits, `-`, and
/// `_`, so that it can be written into a log as it is.
fn request_id[T: HasHeaders](message: T) -> Option[String]

/// The name of the operation that `request` calls, if its path is one of `api`, whether or not the
/// service has such an operation, so that the log of a service names each call without reading
/// paths. Its status says whether the service took the call.
fn operation_of(api: Api, request: Request) -> Option[String]

/// Answers `request` if its path is one of `api`: reads the call, gives it to `serve` with
/// `Caller` handled for this request, and writes what it gave. `None` for another path, so that
/// the service can answer the request in another way. A stream cannot be written without
/// `HttpParts`, so a call of an operation that gives one gets 501 before `serve` runs, and
/// `answer_in_parts` answers it. A body larger than 1 MiB is refused with status 413 before it is
/// decoded.
fn answer[C: Decode + Call, E](
  api: Api,
  request: Request,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does E

/// `answer`, with `limit` bytes as the largest body that it takes. A larger body is answered with
/// status 413 and `{"problem": "<why>"}` before it is decoded.
fn answer_within[C: Decode + Call, E](
  api: Api,
  request: Request,
  limit: usize,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does E

/// `answer_within`, with the origins that may call a service that changes something besides its
/// own. A browser sends the origin of its page and `sec-fetch-site`; a call of another site is
/// refused with status 403, and a call with a body is refused with 415 unless its content type is
/// `application/json`.
fn answer_from[C: Decode + Call, E](
  api: Api,
  origins: Array[String],
  request: Request,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does E

/// `answer_from`, with `limit` bytes as the largest body that it takes.
fn answer_within_from[C: Decode + Call, E](
  api: Api,
  origins: Array[String],
  request: Request,
  limit: usize,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does E

/// `answer` for a service whose API has operations that give a `Stream`: the values of such a call
/// are sent one after another, as the events of one long response (PRG-24).
fn answer_in_parts[C: Decode + Call, E](
  api: Api,
  request: Request,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does Http, HttpParts, Async, E

/// `answer_in_parts` with the origins of `answer_from`.
fn answer_in_parts_from[C: Decode + Call, E](
  api: Api,
  origins: Array[String],
  request: Request,
  serve: fn(C) -> Answer does (Caller, E),
) -> Option[Response] does Http, HttpParts, Async, E

/// What the response of the service to a call says, or why the caller cannot use it.
fn read(api: Api, response: Result[Response, HttpError]) -> Result[Answer, CallProblem]

/// Sends `call` to the service at `address`, and gives its answer. For an operation that gives a
/// `Stream`, the answer has the stream, whose values are read as they come.
fn send[C: Encode + Call](
  api: Api,
  address: String,
  call: C,
) -> Answer does Http, Fail[CallProblem]

/// How long a call that `at` sends waits for its answer, unless `send_within` is given another
/// limit: 30 seconds, as a page waits (PRG-23).
fn waiting_time() -> Duration

/// `send`, waiting at most `limit` for the answer. A service that does not answer in time is
/// `Unreachable`, with the same text as for a page, such as `no answer within 30s`. For an
/// operation that gives a `Stream`, the limit is for the start of the answer, not for its values.
fn send_within[C: Encode + Call](
  api: Api,
  address: String,
  limit: Duration,
  call: C,
) -> Answer does Http, Async, Fail[CallProblem]

/// The request for the one call that `body` makes, and the function that makes a message of its
/// response, for a page that keeps its requests as values. `through` is the handler of
/// the API that turns an operation into a call. The message gets the result of the operation, or
/// the problem on the way or the failure that the operation declares, as one `Problem[X]`.
///
/// `body` runs once to find the call, which stops it, and once more with the answer, which gives
/// its result. A body that makes no call is a panic; a second call gets `Unreadable`.
fn exchange[C: Encode + Call, T, X, R, Msg](
  api: Api,
  through: kept fn(
    fn(C) -> Answer does (Fail[CallProblem], Fail[Sent[C]]),
    fn() -> Result[T, X] does R,
  ) -> Result[T, X] does (Fail[CallProblem], Fail[Sent[C]]),
  body: kept fn() -> T does (Fail[X], R),
  message: kept fn(Result[T, Problem[X]]) -> Msg,
) -> (Request, fn(Result[Response, HttpError]) -> Msg)

/// The request for the stream that `body` asks for, and the function that makes a message of each
/// thing that a page hears on it, for a page that keeps what it sends as values.
/// `through` is the handler of the API that turns an operation into a call. `follow` reads the
/// stream and gives what it hears to the function.
///
/// `body` runs once to find the call, which stops it, and once more to learn how a value of the
/// stream is read. A body that makes no call is a panic.
fn listen[C: Encode + Call, T, R, Msg](
  api: Api,
  through: kept fn(
    fn(C) -> Answer does (Fail[CallProblem], Fail[Sent[C]]),
    fn() -> Stream[T] does R,
  ) -> Stream[T] does (Fail[CallProblem], Fail[Sent[C]]),
  body: kept fn() -> Stream[T] does R,
  message: kept fn(Heard[T]) -> Msg,
) -> (Request, fn(Event) -> Msg)

/// Sends `request`, and gives `each` what comes back, until the stream ends or breaks: first the
/// answer, then the data of each event, then `End` or `Broken`. An answer that does not open a
/// stream is given whole, and nothing comes after it.
fn follow[E](request: Request, each: fn(Event) -> Unit does E) -> Unit does Http, E

/// Runs `body` with `Http` answered by `serve` in this process, as `answer_in_parts` answers the
/// calls of `api` over HTTP, with the values of a stream as they come. A request that is not a
/// call of `api` gets 404. Closing the stream of a response that sends values ends that stream on
/// the side of the service too.
fn api_service[C: Decode + Call, T, E](
  api: Api,
  serve: fn(C) -> Answer does (Caller, E),
  body: fn() -> T does (Http, E),
) -> T does Async, E

/// Runs `body` with `Http` answered by `route` in this process, as a test that runs a caller
/// against the real code of the service does. Every request reaches `route`, whatever its address.
fn service[T, E](
  route: fn(Request) -> Response does E,
  body: fn() -> T does (Http, E),
) -> T does E
```

## `std/resilience`
Wrappers that go around a block: retries, a breaker, a limit on how many run at once, and a rate limit. They use `Async`, and `Clock` when they need the time.

```ml
/// How `retry` tries again.
pub type Retry = {
  /// How many tries there are together, the first one included.
  most: usize,
  /// The wait after the first failed try.
  first: Duration,
  /// The longest wait between two tries, before chance is taken off it.
  largest: Duration,
  /// What the wait is multiplied by after each failed try.
  grow: f64,
  /// How much of each wait is left to chance, from 0 to 1.
  chance: f64,
  /// The longest time from the first try to the start of the last one.
  limit: Duration,
  /// The number that makes the waits differ between two programs.
  seed: i64,
}

/// What `retry` does after a failure that the program names.
pub type Decision =
  /// Try again after the wait that the policy gives.
  | Again
  /// Try again after at least this long, as `retry-after` of a response says.
  | After(Duration)
  /// Do not try again.
  | Stop
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// What `retry` tells the program, if it asks.
pub type RetryEvent =
  | WillRetry { next: usize, wait: Duration }
  | GaveUp { tries: usize }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How `breaker` stops asking a service that keeps failing.
pub type Breaker = {
  /// How many failures in a row open the breaker.
  failures: usize,
  /// How long it stays open before a call is let through again.
  open_for: Duration,
}

/// What `breaker` tells the program, if it asks.
pub type BreakerEvent =
  | Waited { wait: Duration }
  | Opened { wait: Duration }
  | Closed
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How the shared state of `breaker`, `at_most`, and `rate` decides.
pub effect Shared {
  /// Whether a call under the breaker `key` may go now, must wait until a time, or waits for the
  /// trial call to answer.
  fn breaker_ask(key: String, now: Time, failures: usize, open_for: Duration) -> BreakerDecision
  /// A channel that wakes when the trial call of the breaker `key` has answered, or `None` if it
  /// has already answered.
  fn breaker_wait(key: String) -> Option[Channel[Unit]]
  /// What happened in a call of the breaker `key`.
  fn breaker_end(key: String, now: Time, outcome: Outcome) -> BreakerEnd
  /// Takes a place under the limit `key` if there is one.
  fn slot_try(key: String, limit: usize) -> Option[i64]
  /// Takes a place under the limit `key`, or queues for the next free one.
  fn slot_enter(key: String, limit: usize) -> SlotTicket
  /// Gives back a place, or leaves the queue before a place was given.
  fn slot_leave(key: String, ticket: i64) -> Unit
  /// Takes a place in the rate `key`, or says when the next place is free.
  fn rate_ask(key: String, limit: usize, span: Duration, now: Time) -> RateDecision
}

/// What a call of the breaker did.
pub type Outcome = Failed | Succeeded | Ignored

/// The answer of the shared state to a breaker.
pub type BreakerDecision = Allow | Until(Time) | ProbeWait deriving (Eq, Debug)
// Traits: Eq, Debug

/// The answer of the shared state to a rate limit.
pub type RateDecision = Take | Next(Time) deriving (Eq, Debug)
// Traits: Eq, Debug

/// A place under `at_most`, or a place in the line for it.
pub type SlotTicket =
  | Taken(i64)
  | Waiting { ticket: i64, channel: Channel[Unit] }

/// What a finished call did to a breaker.
pub type BreakerEnd = Nothing | Opened(Duration) | Closed

/// Whether a full limit waits or refuses.
pub type Full =
  | Wait
  | Refuse
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Why a call did not run under `at_most` or `rate`. `wait` says how long until a place may be
/// free, if that is known.
pub type Busy = { wait: Option[Duration] } deriving (Eq, Debug)
// Traits: Eq, Debug

/// What `at_most` and `rate` tell the program, if it asks.
pub type LimitEvent =
  | Waited { wait: Option[Duration] }
  | Refused { wait: Option[Duration] }
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// How `rate` limits calls in a time.
pub type Rate = { limit: usize, span: Duration }
```

```ml
/// A retry setup with five tries, waits from 100 ms that double up to 5 s, a fifth left to
/// chance, and a limit of 30 s.
fn retry_policy() -> Retry

/// Runs `body`, and tries it again when it fails with a failure that `decide` names. `decide`
/// gives `Again` or `After` to try again, and `Stop` to give up. A wait grows from `first` by
/// `grow`, stops at `largest`, and has `chance` of it taken at random from the try number and
/// `seed`; `After(d)` waits at least `d`. It gives up and raises the last failure when `most`
/// tries are used or `limit` time has passed. `report`, if given, sees each wait and the end.
fn retry[T, X, E](
  settings: Retry,
  decide: fn(X) -> Decision,
  report: Option[fn(RetryEvent) -> Unit does E] = None,
  body: fn() -> T does (Async, Clock, Fail[X], E),
) -> T does (Async, Clock, Fail[X], E)

/// The `retry-after` header of a response, as a wait. It reads whole seconds or an HTTP date. It
/// gives `None` if the header is not there or cannot be read.
fn retry_after(response: Response, now: Time) -> Option[Duration]

/// A breaker setup with 5 failures in a row and 30 seconds open.
fn breaker_policy() -> Breaker

/// Runs `body` with one shared state for all breakers, limits, and rates inside it. It wakes
/// waiting tasks, so it needs `Async`.
fn shared[T, E](body: fn() -> T does (Shared, E)) -> T does (Async, E)

/// Runs `body` under the breaker `key`. When the service has failed `failures` times in a row, the
/// breaker opens for `open_for`: calls then wait for that time instead of asking. After that time
/// exactly one call tries `body`; the others wait until it answered, then run if it succeeded or
/// wait again if it failed. `counts` names the failures that count for this service; other
/// failures leave the breaker as it was. A call that succeeds closes the breaker. `report`, if
/// given, sees waits and the opening.
fn breaker[T, X, E](
  key: String,
  settings: Breaker,
  counts: fn(X) -> Bool,
  report: Option[fn(BreakerEvent) -> Unit does E] = None,
  body: fn() -> T does (Async, Clock, Shared, Fail[X], E),
) -> T does (Async, Clock, Shared, Fail[X], E)

/// Runs `body` when fewer than `limit` calls under `key` are running. Other calls wait for a
/// place when `when_full` is `Wait`, in the order in which they came and woken when a place is
/// free, or the call gives `Err` with `Refused` when it is `Refuse`. A cancelled waiter leaves the
/// queue. It gives `Ok` with the result of `body`. Under `Shared`.
fn at_most[T, E](
  key: String,
  limit: usize,
  when_full: Full,
  report: Option[fn(LimitEvent) -> Unit does E] = None,
  body: fn() -> T does (Async, Shared, E),
) -> Result[T, Busy] does (Async, Shared, E)

/// A rate of `limit` calls in each `span`.
fn rate_policy(limit: usize, span: Duration) -> Rate

/// Runs `body` when fewer than `policy.limit` calls under `key` were taken in the last
/// `policy.span`. Other calls wait for the next place when `when_full` is `Wait`, or give `Err`
/// with `Refused` when it is `Refuse`. Under `Clock` and `Shared`.
fn rate[T, E](
  key: String,
  policy: Rate,
  when_full: Full,
  report: Option[fn(LimitEvent) -> Unit does E] = None,
  body: fn() -> T does (Async, Clock, Shared, E),
) -> Result[T, Busy] does (Async, Clock, Shared, E)
```

## `std/result`
Functions of `Result`. `value.is_ok()` finds them without an import.

```ml
/// Whether the value is `Ok`.
fn is_ok[T, E](result: local Result[T, E]) -> Bool

/// Whether the value is `Err`.
fn is_err[T, E](result: local Result[T, E]) -> Bool

/// Changes the value if it is `Ok`.
fn map[T, U, E, X](
  result: local Result[T, E],
  change: fn(T) -> U does X,
) -> Result[U, E] does X

/// Changes the error if it is `Err`.
fn map_err[T, E, F, X](
  result: local Result[T, E],
  change: fn(E) -> F does X,
) -> Result[T, F] does X

/// Uses `next` to make the next step from the value if it is `Ok`.
fn and_then[T, U, E, X](
  result: local Result[T, E],
  next: fn(T) -> Result[U, E] does X,
) -> Result[U, E] does X

/// The value, or `default` if it is `Err`.
fn unwrap_or[T, E](result: local Result[T, E], default: T) -> T

/// The value, or what `make` gives for the error if it is `Err`.
fn unwrap_or_else[T, E, X](result: local Result[T, E], make: fn(E) -> T does X) -> T does X

/// The value as `Some` if it is `Ok`, and `None` otherwise.
fn ok[T, E](result: local Result[T, E]) -> Option[T]

/// The error as `Some` if it is `Err`, and `None` otherwise.
fn err[T, E](result: local Result[T, E]) -> Option[E]

/// The value if it is `Ok`, and fails with the error if it is `Err`.
fn or_fail[T, E](result: local Result[T, E]) -> T does Fail[E]

/// The value, or stops the program with `message` if it is `Err`.
///
/// Only for a result that can fail because of a bug. For one that input can make fail, `unwrap_or`
/// gives a default, and `or_fail` gives the error.
fn expect[T, E](result: local Result[T, E], message: local String) -> T

/// This result, or `other` if this one is `Err`.
fn or[T, E](result: local Result[T, E], other: Result[T, E]) -> Result[T, E]

/// Uses `next` for the error if this is `Err`. The result that `next` gives may have another
/// error type.
fn or_else[T, E, F, X](
  result: local Result[T, E],
  next: fn(E) -> Result[T, F] does X,
) -> Result[T, F] does X
```

## `std/set`
Sets, which keep values without repeats.  A set is a map from its elements to `()`, so its elements are kept in a balanced tree and are visited in order.

- `Set[T]`, an opaque type. A collection of different values, with no order of adding. Traits: `Eq`, `Debug`, `Iter`, `ToAttribute`, `FromAttribute`, `Encode`, `Decode`.

```ml
/// An empty set.
fn new[T]() -> Set[T]

/// A set built from `items`, without repeats. For elements that are equal by `Ord`, the first
/// element stays.
fn from_array[T: Ord](items: local Array[T]) -> Set[T]

/// A set with the same elements, and also `item`. If an equal element by `Ord` is already in
/// the set, that earlier element stays.
fn insert[T: Ord](set: local Set[T], item: T) -> Set[T]

/// Whether the set has `item`.
fn contains[T: Ord](set: local Set[T], item: local T) -> Bool

/// A set without `item`, if it had it.
fn remove[T: Ord](set: local Set[T], item: local T) -> Set[T]

/// How many elements the set has.
fn len[T](set: local Set[T]) -> usize

/// Whether the set has no elements.
fn is_empty[T](set: local Set[T]) -> Bool

/// The smallest element, if the set is not empty.
fn first[T](set: local Set[T]) -> Option[T]

/// The largest element, if the set is not empty.
fn last[T](set: local Set[T]) -> Option[T]

/// The elements that are in either set, or in both. If an element is equal by `Ord` to one in
/// `other`, the element of this set stays.
fn union[T: Ord](set: local Set[T], other: local Set[T]) -> Set[T]

/// The elements that are in both sets. If an element is equal by `Ord` to one in `other`, the
/// element of this set stays.
fn intersection[T: Ord](set: local Set[T], other: local Set[T]) -> Set[T]

/// The elements of the set that `other` does not have.
fn difference[T: Ord](set: Set[T], other: local Set[T]) -> Set[T]

/// Whether every element of the set is also in `other`.
fn is_subset[T: Ord](set: local Set[T], other: local Set[T]) -> Bool

/// Whether the two sets have no elements in common.
fn is_disjoint[T: Ord](set: local Set[T], other: local Set[T]) -> Bool

/// Changes each element, keeping the first of any results that are equal by `Ord`.
fn map[T, B: Ord, E](set: local Set[T], change: fn(T) -> B does E) -> Set[B] does E

/// Keeps the elements for which `condition` is true, in order.
fn filter[T, E](set: local Set[T], condition: fn(T) -> Bool does E) -> Set[T] does E

/// Combines all elements into one value, in order. It begins with `start`, and adds one element
/// at a time.
fn fold[T, R, E](set: local Set[T], start: R, combine: fn(R, T) -> R does E) -> R does E

/// The elements of the set, in order.
fn to_array[T](set: local Set[T]) -> Array[T]
```

## `std/settings`
Filling a record from defaults, a TOML, YAML, or JSON file, environment variables with a prefix, and the command line, in the order that the program writes. The fields of the type are found through `Decode`, so a field without a default is read from the environment and the command line too, and is reported by its name when it is nowhere.

Works only in native programs (`[PKG-03]`).

- `Sources[T]`, an opaque type. The sources so far, and the object that they make together. `T` is the type that `read` will fill, whose field names are found through `Decode` before the environment and command line are read.

```ml
/// One thing that is wrong with a setting, and where the value came from.
pub type Problem = { source: String, place: String, problem: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// Starts the settings with a `Json` object of default values, and finds the fields of `T` through
/// `Decode` so that fields without a default are read from the environment and the command line
/// too.
fn defaults[T: Decode](json: Json) -> Sources[T]

/// The same as `defaults`, from a value that `Encode` writes.
fn defaults_of[T: Encode + Decode](value: T) -> Sources[T]

/// Adds a TOML text as one source, with `name` in its problems.
fn with_toml[T](sources: Sources[T], name: String, text: local String) -> Sources[T]

/// Adds a YAML text as one source, with `name` in its problems.
fn with_yaml[T](sources: Sources[T], name: String, text: local String) -> Sources[T]

/// Adds a JSON text as one source, with `name` in its problems.
fn with_json[T](sources: Sources[T], name: String, text: local String) -> Sources[T]

/// Adds a file as one source. The name of the file says whether it is TOML, YAML, or JSON. A file
/// that cannot be read is one of the problems.
fn with_file[T](sources: Sources[T], path: String) -> Sources[T] does Files

/// The same as `with_file`, but a file that is not there does nothing.
fn with_optional_file[T](sources: Sources[T], path: String) -> Sources[T] does Files

/// Adds environment variables that start with `prefix` as one source. The name of each setting is
/// the upper-case names of its path joined with `_`, so `database_url` is `PREFIX_DATABASE_URL`.
/// A value of a setting whose default is text stays text; another value is read as YAML.
fn with_env[T](sources: Sources[T], prefix: String) -> Sources[T] does Env

/// Adds the arguments of the command line as one source, such as `--port 8080` or
/// `--port=8080`. `_` and `-` in a name are the same, and `--` may be left out only for values
/// after a name. A Boolean setting may stand alone to mean `true`.
fn with_args[T](sources: Sources[T]) -> Sources[T] does Env

/// The same as `with_args`, with the arguments given.
fn with_arguments[T](sources: Sources[T], arguments: Array[String]) -> Sources[T]

/// Reads the record of type `T` from the sources, and gives all the problems in one list. A
/// value that fails is replaced by its default so that the next problem can be found. No value,
/// and no `Secret`, is in a problem.
fn read[T: Decode](sources: Sources[T]) -> Result[T, Array[Problem]]
```

## `std/string`
Functions for text. `text.byte_len()` finds them without an import.

```ml
/// How many bytes the text needs in UTF-8. That is not the number of its characters.
fn byte_len(text: local String) -> usize

/// The characters of the text, each as a Unicode scalar value.
fn chars(text: local String) -> Array[Char]

/// A text made of the characters, in order.
fn from_chars(characters: local Array[Char]) -> String

/// The bytes of the text in UTF-8.
fn to_bytes(text: local String) -> Array[u8]

/// The text that the bytes are in UTF-8. `None` if they are not UTF-8.
fn from_bytes(bytes: local Array[u8]) -> Option[String]

/// Whether the text has no characters.
fn is_empty(text: local String) -> Bool

/// Whether `part` appears in the text.
fn contains(text: local String, part: local String) -> Bool

/// Whether the text begins with `start`.
fn starts_with(text: local String, start: local String) -> Bool

/// Whether the text ends with `end`.
fn ends_with(text: local String, end: local String) -> Bool

/// The pieces of the text between the separators, from the left. Panics if the separator is empty;
/// `checked_split` gives `None` instead.
fn split(text: local String, separator: local String) -> Array[String]

/// The two pieces around the first separator, or `None` if there is no separator. Panics if the
/// separator is empty; `checked_split_once` gives `None` instead.
fn split_once(text: local String, separator: local String) -> Option[(String, String)]

/// `split`, or `None` if the separator is empty.
fn checked_split(text: local String, separator: local String) -> Option[Array[String]]

/// `split_once`, which is also `None` if the separator is empty.
fn checked_split_once(text: local String, separator: local String) -> Option[(String, String)]

/// The lines of the text. Each line ends with `\n` or `\r\n`.
fn lines(text: local String) -> Array[String]

/// The text without spaces, tabs, and line ends at both ends.
fn trim(text: local String) -> String

/// The text without spaces, tabs, and line ends at the start.
fn trim_start(text: local String) -> String

/// The text without spaces, tabs, and line ends at the end.
fn trim_end(text: local String) -> String

/// The text with every `part` changed to `new`, from the left. Panics if `part` is empty or the
/// result is too long (`[TYP-62]`); `checked_replace` gives `None` instead.
fn replace(text: local String, part: local String, new: local String) -> String

/// `replace`, or `None` if `part` is empty or the text cannot be that long.
fn checked_replace(
  text: local String,
  part: local String,
  new: local String,
) -> Option[String]

/// The parts with `separator` between them.
fn join(separator: local String, parts: local Array[String]) -> String

/// The text repeated `count` times. Panics if the result is too long (`[TYP-62]`); `checked_repeat`
/// gives `None` instead.
fn repeat(text: local String, count: usize) -> String

/// The text with its characters in the opposite order.
fn reverse(text: local String) -> String

/// The text in capital letters, by the rules of Unicode that do not depend on a language.
fn to_upper(text: local String) -> String

/// The text in small letters, by the rules of Unicode that do not depend on a language.
fn to_lower(text: local String) -> String

/// The text without `start` at the beginning, or `None` if it does not begin with `start`.
fn strip_prefix(text: local String, start: local String) -> Option[String]

/// The text without `end` at the end, or `None` if it does not end with `end`.
fn strip_suffix(text: local String, end: local String) -> Option[String]

/// The number of characters in the text.
fn char_count(text: local String) -> usize

/// The first `count` characters, or the whole text if it has fewer.
fn take(text: local String, count: usize) -> String

/// The text without its first `count` characters, or empty text if it has fewer.
fn skip(text: local String, count: usize) -> String

/// The text with `fill` added at the start until it has `count` characters. It is unchanged if it
/// already has them. Panics if the result is too long (`[TYP-62]`); `checked_pad_start` gives `None`
/// instead.
fn pad_start(text: local String, count: usize, fill: Char) -> String

/// The text with `fill` added at the end until it has `count` characters. It is unchanged if it
/// already has them. Panics if the result is too long (`[TYP-62]`); `checked_pad_end` gives `None`
/// instead.
fn pad_end(text: local String, count: usize, fill: Char) -> String

/// `repeat`, or `None` if the text cannot be that long.
fn checked_repeat(text: local String, count: usize) -> Option[String]

/// `pad_start`, or `None` if the text cannot be that long.
fn checked_pad_start(text: local String, count: usize, fill: Char) -> Option[String]

/// `pad_end`, or `None` if the text cannot be that long.
fn checked_pad_end(text: local String, count: usize, fill: Char) -> Option[String]
```

## `std/testing`
What only tests can do.

```ml
/// Runs `body`, which has to panic, and gives the message of the panic. Only a test can call it.
///
/// The `defer` expressions that are pending in `body` do not run, as in a program that panics.
fn assert_panics[T, E](body: fn() -> T does E) -> String does E
```

## `std/toml`
TOML 1.0: reading text into `Json` or values through `Decode`, and writing `Json` as TOML.

```ml
/// Reads TOML text into a `Json` value. A table becomes an object, an array of tables a list, and
/// an integer that does not fit an `f64` exactly a text of its digits. A failure names the line
/// and column.
fn parse(text: local String) -> Json does Fail[DecodeError]

/// Reads a value of a type from TOML text through `Decode`.
fn decode_text[T: Decode](text: local String) -> T does Fail[DecodeError]

/// Writes a JSON value as TOML text. The value at the top has to be an object.
fn to_text(json: local Json) -> String

/// Writes a value of a type as TOML text through `Encode`.
fn encode_text[T: Encode](value: T) -> String
```

## `std/trace`
Traces: which parts the work for a request has, how long each took, and which program did it.

```ml
/// A place in a trace, as the header `traceparent` names it: the ID of the trace with 32 hex
/// digits, the ID of a span with 16, and whether the trace is kept.
pub type Place = { trace: String, span: String, is_kept: Bool }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug

/// What a span stands for.
pub type SpanKind =
  /// A part of the work of a program.
  | Internal
  /// The answer to a request.
  | Server
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// A piece of work that ended.
pub type Span = {
  name: String,
  kind: SpanKind,
  place: Place,
  /// The ID of the span that it is a part of.
  parent: Option[String],
  fields: Array[Field],
  start: Time,
  /// Whether it was left by a failure or stopped, or its answer has a status from 500 on.
  has_failed: Bool,
}
  deriving (Eq, Debug)
// Traits: Eq, Debug

/// Following the work of a program, wherever its handler sends the spans.
pub effect Trace {
  /// The place in the trace that the code runs in.
  fn current() -> Option[Place]
  /// Starts a span below `parent`, or a new trace. `None` if nobody keeps it.
  fn begin(parent: Option[Place]) -> Option[(Place, Time)]
  /// Gives a span that ended now to the handler.
  fn end(span: Span) -> Unit
}
```

```ml
/// Runs `body` as a span with this name and these fields, a part of the span around it, also in
/// tasks that `body` starts. The fields become JSON only if the span is sent.
fn span[T, E](
  name: String,
  fields: Array[Field],
  body: fn() -> T does (Trace, E),
) -> T does Trace, E

/// Answers a request with `body` as a span with the method and the path as its name, and the
/// status as a field. If the request has the header `traceparent`, the span is a part of the
/// caller's.
fn request[E](
  request: Request,
  body: fn() -> Response does (Trace, E),
) -> Response does Trace, E

/// Runs `body`, and gives each of its requests the header `traceparent` with the span around this
/// call, so that the spans of the service that is asked are parts of that span.
fn passed_on[T, E](body: fn() -> T does (Http, E)) -> T does Http, Trace, E

/// Runs `body`, and sends its spans once a second to `url`, which takes them as OTLP over HTTP with
/// JSON, such as `http://127.0.0.1:4318/v1/traces` of an OpenTelemetry Collector or of Jaeger.
/// `service` is the name of the program there. The spans of the last second are sent when `body`
/// ends or is stopped. If they cannot be sent, they are lost, and the log has a warning when that
/// starts. A trace whose caller does not keep it is not sent.
fn sent_to[T, E](
  url: String,
  service: String,
  body: fn() -> T does (Trace, Async, E),
) -> T does Http, Async, Clock, Random, Log, E

/// Runs `body` and keeps none of its spans. `request` and `passed_on` still carry the trace of a
/// caller on.
fn ignored[T, E](body: fn() -> T does (Trace, E)) -> T does E

/// Runs `body` and gives its result with its spans in the order in which they ended, for a test.
/// Their IDs are numbers from 1 on, and each starts at the start of 1970.
fn collected[T, E](body: fn() -> T does (Trace, E)) -> (T, Array[Span]) does E
```

## `std/u16`
Functions for `u16`.

```ml
/// Reads a whole number such as `12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> u16 does Fail[ParseError]

fn to_i32(value: u16) -> i32

fn to_i64(value: u16) -> i64

fn to_u32(value: u16) -> u32

fn to_u64(value: u16) -> u64

fn to_usize(value: u16) -> usize

fn to_f64(value: u16) -> f64

fn to_f32(value: u16) -> f32

fn try_to_i8(value: u16) -> Option[i8]

fn try_to_i16(value: u16) -> Option[i16]

fn try_to_u8(value: u16) -> Option[u8]

fn checked_add(value: u16, other: u16) -> Option[u16]

fn checked_sub(value: u16, other: u16) -> Option[u16]

fn checked_mul(value: u16, other: u16) -> Option[u16]

/// `None` if `other` is zero.
fn checked_div(value: u16, other: u16) -> Option[u16]

/// `None` if `other` is zero.
fn checked_rem(value: u16, other: u16) -> Option[u16]

fn saturating_add(value: u16, other: u16) -> u16

fn saturating_sub(value: u16, other: u16) -> u16

fn saturating_mul(value: u16, other: u16) -> u16

fn wrapping_add(value: u16, other: u16) -> u16

fn wrapping_sub(value: u16, other: u16) -> u16

fn wrapping_mul(value: u16, other: u16) -> u16

fn bit_and(value: u16, other: u16) -> u16

fn bit_or(value: u16, other: u16) -> u16

fn bit_xor(value: u16, other: u16) -> u16

fn bit_not(value: u16) -> u16

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 16 or more, the width of `u16`; `checked_shift_left` gives `None` instead.
fn shift_left(value: u16, count: usize) -> u16

/// `value` moved `count` bits to the right. Panics if `count` is 16 or more, the width of `u16`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: u16, count: usize) -> u16

/// `shift_left`, or `None` if `count` is 16 or more, the width of `u16`.
fn checked_shift_left(value: u16, count: usize) -> Option[u16]

/// `shift_right`, or `None` if `count` is 16 or more, the width of `u16`.
fn checked_shift_right(value: u16, count: usize) -> Option[u16]

/// The larger of `value` and `other`.
fn max(value: u16, other: u16) -> u16

/// The smaller of `value` and `other`.
fn min(value: u16, other: u16) -> u16

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: u16, low: u16, high: u16) -> u16

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: u16, low: u16, high: u16) -> Option[u16]

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: u16, exponent: u32) -> u16

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: u16, exponent: u32) -> Option[u16]
```

## `std/u32`
Functions for `u32`.

```ml
/// Reads a whole number such as `12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> u32 does Fail[ParseError]

fn to_i64(value: u32) -> i64

fn to_u64(value: u32) -> u64

fn to_usize(value: u32) -> usize

fn to_f64(value: u32) -> f64

fn round_to_f32(value: u32) -> f32

fn try_to_i8(value: u32) -> Option[i8]

fn try_to_i16(value: u32) -> Option[i16]

fn try_to_i32(value: u32) -> Option[i32]

fn try_to_u8(value: u32) -> Option[u8]

fn try_to_u16(value: u32) -> Option[u16]

fn checked_add(value: u32, other: u32) -> Option[u32]

fn checked_sub(value: u32, other: u32) -> Option[u32]

fn checked_mul(value: u32, other: u32) -> Option[u32]

/// `None` if `other` is zero.
fn checked_div(value: u32, other: u32) -> Option[u32]

/// `None` if `other` is zero.
fn checked_rem(value: u32, other: u32) -> Option[u32]

fn saturating_add(value: u32, other: u32) -> u32

fn saturating_sub(value: u32, other: u32) -> u32

fn saturating_mul(value: u32, other: u32) -> u32

fn wrapping_add(value: u32, other: u32) -> u32

fn wrapping_sub(value: u32, other: u32) -> u32

fn wrapping_mul(value: u32, other: u32) -> u32

fn bit_and(value: u32, other: u32) -> u32

fn bit_or(value: u32, other: u32) -> u32

fn bit_xor(value: u32, other: u32) -> u32

fn bit_not(value: u32) -> u32

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 32 or more, the width of `u32`; `checked_shift_left` gives `None` instead.
fn shift_left(value: u32, count: usize) -> u32

/// `value` moved `count` bits to the right. Panics if `count` is 32 or more, the width of `u32`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: u32, count: usize) -> u32

/// `shift_left`, or `None` if `count` is 32 or more, the width of `u32`.
fn checked_shift_left(value: u32, count: usize) -> Option[u32]

/// `shift_right`, or `None` if `count` is 32 or more, the width of `u32`.
fn checked_shift_right(value: u32, count: usize) -> Option[u32]

/// The larger of `value` and `other`.
fn max(value: u32, other: u32) -> u32

/// The smaller of `value` and `other`.
fn min(value: u32, other: u32) -> u32

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: u32, low: u32, high: u32) -> u32

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: u32, low: u32, high: u32) -> Option[u32]

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: u32, exponent: u32) -> u32

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: u32, exponent: u32) -> Option[u32]
```

## `std/u64`
Functions for `u64`.

```ml
/// Reads a whole number such as `12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> u64 does Fail[ParseError]

fn round_to_f64(value: u64) -> f64

fn round_to_f32(value: u64) -> f32

fn try_to_i8(value: u64) -> Option[i8]

fn try_to_i16(value: u64) -> Option[i16]

fn try_to_i32(value: u64) -> Option[i32]

fn try_to_i64(value: u64) -> Option[i64]

fn try_to_u8(value: u64) -> Option[u8]

fn try_to_u16(value: u64) -> Option[u16]

fn try_to_u32(value: u64) -> Option[u32]

fn try_to_usize(value: u64) -> Option[usize]

fn checked_add(value: u64, other: u64) -> Option[u64]

fn checked_sub(value: u64, other: u64) -> Option[u64]

fn checked_mul(value: u64, other: u64) -> Option[u64]

/// `None` if `other` is zero.
fn checked_div(value: u64, other: u64) -> Option[u64]

/// `None` if `other` is zero.
fn checked_rem(value: u64, other: u64) -> Option[u64]

fn saturating_add(value: u64, other: u64) -> u64

fn saturating_sub(value: u64, other: u64) -> u64

fn saturating_mul(value: u64, other: u64) -> u64

fn wrapping_add(value: u64, other: u64) -> u64

fn wrapping_sub(value: u64, other: u64) -> u64

fn wrapping_mul(value: u64, other: u64) -> u64

fn bit_and(value: u64, other: u64) -> u64

fn bit_or(value: u64, other: u64) -> u64

fn bit_xor(value: u64, other: u64) -> u64

fn bit_not(value: u64) -> u64

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 64 or more, the width of `u64`; `checked_shift_left` gives `None` instead.
fn shift_left(value: u64, count: usize) -> u64

/// `value` moved `count` bits to the right. Panics if `count` is 64 or more, the width of `u64`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: u64, count: usize) -> u64

/// `shift_left`, or `None` if `count` is 64 or more, the width of `u64`.
fn checked_shift_left(value: u64, count: usize) -> Option[u64]

/// `shift_right`, or `None` if `count` is 64 or more, the width of `u64`.
fn checked_shift_right(value: u64, count: usize) -> Option[u64]

/// The larger of `value` and `other`.
fn max(value: u64, other: u64) -> u64

/// The smaller of `value` and `other`.
fn min(value: u64, other: u64) -> u64

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: u64, low: u64, high: u64) -> u64

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: u64, low: u64, high: u64) -> Option[u64]

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: u64, exponent: u32) -> u64

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: u64, exponent: u32) -> Option[u64]
```

## `std/u8`
Functions for `u8`.

```ml
/// Reads a whole number such as `12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> u8 does Fail[ParseError]

fn to_i16(value: u8) -> i16

fn to_i32(value: u8) -> i32

fn to_i64(value: u8) -> i64

fn to_u16(value: u8) -> u16

fn to_u32(value: u8) -> u32

fn to_u64(value: u8) -> u64

fn to_usize(value: u8) -> usize

fn to_f64(value: u8) -> f64

fn to_f32(value: u8) -> f32

fn try_to_i8(value: u8) -> Option[i8]

fn checked_add(value: u8, other: u8) -> Option[u8]

fn checked_sub(value: u8, other: u8) -> Option[u8]

fn checked_mul(value: u8, other: u8) -> Option[u8]

/// `None` if `other` is zero.
fn checked_div(value: u8, other: u8) -> Option[u8]

/// `None` if `other` is zero.
fn checked_rem(value: u8, other: u8) -> Option[u8]

fn saturating_add(value: u8, other: u8) -> u8

fn saturating_sub(value: u8, other: u8) -> u8

fn saturating_mul(value: u8, other: u8) -> u8

fn wrapping_add(value: u8, other: u8) -> u8

fn wrapping_sub(value: u8, other: u8) -> u8

fn wrapping_mul(value: u8, other: u8) -> u8

fn bit_and(value: u8, other: u8) -> u8

fn bit_or(value: u8, other: u8) -> u8

fn bit_xor(value: u8, other: u8) -> u8

fn bit_not(value: u8) -> u8

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 8 or more, the width of `u8`; `checked_shift_left` gives `None` instead.
fn shift_left(value: u8, count: usize) -> u8

/// `value` moved `count` bits to the right. Panics if `count` is 8 or more, the width of `u8`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: u8, count: usize) -> u8

/// `shift_left`, or `None` if `count` is 8 or more, the width of `u8`.
fn checked_shift_left(value: u8, count: usize) -> Option[u8]

/// `shift_right`, or `None` if `count` is 8 or more, the width of `u8`.
fn checked_shift_right(value: u8, count: usize) -> Option[u8]

/// The larger of `value` and `other`.
fn max(value: u8, other: u8) -> u8

/// The smaller of `value` and `other`.
fn min(value: u8, other: u8) -> u8

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: u8, low: u8, high: u8) -> u8

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: u8, low: u8, high: u8) -> Option[u8]

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: u8, exponent: u32) -> u8

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: u8, exponent: u32) -> Option[u8]
```

## `std/usize`
Functions for `usize`.

```ml
/// Reads a whole number such as `12`. Nothing else can be in the text, not even spaces.
fn parse(text: local String) -> usize does Fail[ParseError]

fn to_i64(value: usize) -> i64

fn to_u64(value: usize) -> u64

fn to_f64(value: usize) -> f64

fn round_to_f32(value: usize) -> f32

fn try_to_i8(value: usize) -> Option[i8]

fn try_to_i16(value: usize) -> Option[i16]

fn try_to_i32(value: usize) -> Option[i32]

fn try_to_u8(value: usize) -> Option[u8]

fn try_to_u16(value: usize) -> Option[u16]

fn try_to_u32(value: usize) -> Option[u32]

fn checked_add(value: usize, other: usize) -> Option[usize]

fn checked_sub(value: usize, other: usize) -> Option[usize]

fn checked_mul(value: usize, other: usize) -> Option[usize]

/// `None` if `other` is zero.
fn checked_div(value: usize, other: usize) -> Option[usize]

/// `None` if `other` is zero.
fn checked_rem(value: usize, other: usize) -> Option[usize]

fn saturating_add(value: usize, other: usize) -> usize

fn saturating_sub(value: usize, other: usize) -> usize

fn saturating_mul(value: usize, other: usize) -> usize

fn wrapping_add(value: usize, other: usize) -> usize

fn wrapping_sub(value: usize, other: usize) -> usize

fn wrapping_mul(value: usize, other: usize) -> usize

fn bit_and(value: usize, other: usize) -> usize

fn bit_or(value: usize, other: usize) -> usize

fn bit_xor(value: usize, other: usize) -> usize

fn bit_not(value: usize) -> usize

/// `value` moved `count` bits to the left, and the bits that leave the type are lost. Panics if
/// `count` is 53 or more, the width of `usize`; `checked_shift_left` gives `None` instead.
fn shift_left(value: usize, count: usize) -> usize

/// `value` moved `count` bits to the right. Panics if `count` is 53 or more, the width of `usize`;
/// `checked_shift_right` gives `None` instead.
fn shift_right(value: usize, count: usize) -> usize

/// `shift_left`, or `None` if `count` is 53 or more, the width of `usize`.
fn checked_shift_left(value: usize, count: usize) -> Option[usize]

/// `shift_right`, or `None` if `count` is 53 or more, the width of `usize`.
fn checked_shift_right(value: usize, count: usize) -> Option[usize]

/// The larger of `value` and `other`.
fn max(value: usize, other: usize) -> usize

/// The smaller of `value` and `other`.
fn min(value: usize, other: usize) -> usize

/// `value` limited to `low` to `high`. Panics if `low` is larger than `high`; `checked_clamp` gives
/// `None` instead.
fn clamp(value: usize, low: usize, high: usize) -> usize

/// `clamp`, or `None` if `low` is larger than `high`.
fn checked_clamp(value: usize, low: usize, high: usize) -> Option[usize]

/// `value` raised to `exponent`, by squaring. Panics if a result does not fit; `checked_pow` gives
/// `None` instead.
fn pow(value: usize, exponent: u32) -> usize

/// `value` raised to `exponent`, or `None` if a result does not fit.
fn checked_pow(value: usize, exponent: u32) -> Option[usize]
```

## `std/uuid`
UUIDs: 128 bits that name something, such as the row of a table.

- `Uuid`, an opaque type. A UUID, such as `0192f3c1-7c4e-7b0a-9d53-0c6a2b1e4f88`. Traits: `Eq`, `Ord`, `Display`, `Debug`, `ToAttribute`, `FromAttribute`, `Encode`, `Decode`, `ToPart`, `FromColumn`.

```ml
/// Text that is not a UUID.
pub type UuidError = { text: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// Reads a UUID: 32 digits and letters from `a` to `f`, large or small, in groups of 8, 4, 4, 4,
/// and 12 with `-` between them.
fn parse(text: String) -> Uuid does Fail[UuidError]

/// A new UUID of random bits (version 4).
fn new_random() -> Uuid does Random
```

## `std/yaml`
YAML 1.2 as people use it: maps, lists, scalars over several lines, block texts, anchors with a limit, several documents, and merge keys from YAML 1.1. Tags and complex keys are a clear failure.

```ml
/// Reads YAML text into a `Json` value. `no`, `yes`, `on`, and `off` are text, as YAML 1.2 says.
/// A text that holds more than one document is a failure; `parse_all` reads all of them.
fn parse(text: local String) -> Json does Fail[DecodeError]

/// Reads all documents of a YAML text, in order. An empty text has none.
fn parse_all(text: local String) -> Array[Json] does Fail[DecodeError]

/// Reads a value of a type from YAML text through `Decode`.
fn decode_text[T: Decode](text: local String) -> T does Fail[DecodeError]

/// Writes a JSON value as YAML text. Text is in double quotes, so `no` stays text.
fn to_text(json: local Json) -> String

/// Writes a value of a type as YAML text through `Encode`.
fn encode_text[T: Encode](value: T) -> String
```

## `std/zone`
Time zones, by their names in the database of the IANA, such as `Europe/Stockholm`.  A `Time` is a moment and has no zone. The functions here say what the calendars and clocks of a zone show at a moment, and at which moment they show something.

- `Zone`, an opaque type. A time zone that the database has. Traits: `Eq`, `Ord`, `Display`, `Debug`, `Encode`, `Decode`.

```ml
/// A name that the database of time zones does not have.
pub type ZoneError = { name: String }
  deriving (Eq, Debug)
// Traits: Eq, Display, Debug
```

```ml
/// The zone with a name, written as the database writes it.
fn named(name: String) -> Zone does Fail[ZoneError]

/// The zone of UTC, whose clocks never change.
fn utc() -> Zone

/// The seconds that the clocks of a zone are ahead of UTC at a moment: 3600 in Stockholm in
/// winter, and -18000 in New York.
fn offset(zone: local Zone, time: local Time) -> i64

/// What the calendars and clocks of a zone show at a moment. `zone.at(Clock.now()).date` is the
/// date of today there.
fn at(zone: local Zone, time: local Time) -> DateTime

/// The moments at which the calendars and clocks of a zone show this, the earliest first. Almost
/// always there is one. There is none in the hour that clocks jump over in spring, and there are
/// two in the hour that they show twice in autumn.
fn times(zone: local Zone, shown: local DateTime) -> Array[Time]

/// The moment at which the calendars and clocks of a zone show this. If they show it twice, it is
/// the first time. If they jump over it, it is as much later as they jump: 02:30 becomes 03:30.
/// A program that wants something else, or wants to ask, uses `times`.
fn time(zone: local Zone, shown: local DateTime) -> Time

/// The first moment of a date in a zone. That is midnight, or the end of the jump if the clocks
/// jump over midnight.
fn start_of_day(zone: local Zone, day: Date) -> Time
```
