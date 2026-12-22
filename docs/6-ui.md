# The page library `ui`

What the pages of the examples use, module by module: each public type, effect, trait, and function with the comment above it. `ui` is an example package of the repository, not part of the standard library, and a package that uses it names it under `[dependencies]` and `[trust]` as part 8 of [the language](1-language.md) says. Under each type, `Traits:` lists the public traits that it implements. A function of the module of a type is called on a value, so `page.div` is called as `page.div { ... }` (`[EXP-39]`).

This page is generated from `examples/ui/src/` by `cargo xtask codegen`. Do not edit it.

## `ui/answers`
The answers to the first calls of a page, which a server writes into the page as JSON, so that
the script of the page takes them from there instead of sending the calls again.

A call is found by its whole request: method, URL, headers, and body. The page and the server
draw the same components from the same start, so the page asks for the same requests in the same
order, and each recorded answer is used once, for the first request that is the same.

```ml
/// One header, as JSON can carry it.
pub type Field = { name: String, value: String } deriving (Eq, Debug, Codec)

/// A request and the answer that the server gave to it.
pub type Answered = {
  method: String,
  url: String,
  headers: Array[Field],
  body: String,
  status: u16,
  answer_headers: Array[Field],
  answer: String,
} deriving (Eq, Debug, Codec)
```

```ml
/// The id of the element `script` with the answers.
fn element_id() -> String

/// `request` with `response`, or `None` if a body is not text in UTF-8, which JSON cannot carry
/// as text.
fn recorded(request: Request, response: Response) -> Option[Answered]

/// The response of the first answer in `answers` that is for `request`, and the answers without it.
/// `take_answer` of `page.js` finds an answer in the page in the same way.
fn take(answers: Array[Answered], request: Request) -> (Option[Response], Array[Answered])

/// The element `script` with `answers` as JSON, or nothing for none. Its text ends at the first
/// `</script`, and `<!--` changes how it is read, so every `<` is written as `<`, which JSON
/// reads as `<`; in JSON, `<` can only be inside a string.
fn script(answers: Array[Answered]) -> String

/// The answers in the text of the element of `script`, or none if the text is empty or not theirs.
fn read(text: String) -> Array[Answered]
```

## `ui/browser`
What the runner of `ui/screen` needs of the browser: showing elements, hearing what people do,
sending the requests of the page, and keeping its streams open.

## `ui/compact`
A compact design for `Ui`, to show that a view in words of intent can change its look without
a change of its own: the labels are inside the fields, a section is a `fieldset`, a list is
made of `div` elements, and every class starts with `c-`.

```ml
/// Shows what `body` says with `Ui` in the compact design. The elements that `body` emits itself
/// pass through, in their place.
fn design[Event, E](
  body: fn() -> Unit does (Ui[Event], Page[Event], E),
) -> Unit does Page[Event], E
```

## `ui/components`
Components: parts of a page that keep their own state, load their own data, and say in plain
code what happens when people use them.

A component is a plain function that draws, with the effect `View`. It runs again for every
draw. It keeps state with `state`, which gives back the same state on every draw: a state is
found by where `state` is called in the code (`caller`), inside the parts that `keyed` marks.
It reads state with `now`. The code that runs when people use the page, such as the block of a
`button`, has the effect `Action`: it reads state with `now`, changes it with `set`, `change`,
or `send`, and calls a service with `ask`, which waits for the answer.

The rule that holds: a draw changes nothing, and state changes only through changes that are
recorded as values and applied by pure functions (`ui/session`). So a test can list the
changes of a session and compare states, and a server can draw the first page.

```ml
import ui/components with View, button, state
import ui/intent

fn counter() -> Unit does View {
  let count = state(0)
  intent.line("${count.now()} clicks")
  button("Click") { count.change(fn(old) old + 1) }
}
```

```ml
/// What a component can do while it is drawn: say what is on the page, keep state, and load data.
pub effect View = Ui[Event], Page[Event], Parts, State

/// What the code of an event can do: read and change state, call a service and wait for it, and go
/// to another address of the page.
pub effect Action = Changes, State

/// What people do with the page, as the elements of a draw hold it. A component makes them with
/// `button`, `field`, `on_input`, and `link`; the runner makes the others.
pub type Event =
  /// Runs `run`. With `Once`, a second event with the same key does nothing while the first runs.
  | Act { key: String, overlap: Overlap, run: fn() -> Unit does Action }
  /// Goes to an address of the page, as a link does.
  | Go(String)
  /// The browser went to another address, with its buttons for back and forward.
  | Back
  /// The page heard something on the stream with this key.
  | Streamed { stream: String, heard: Heard[Versioned[Json]] }
  /// Listens to the stream with this key again, after a pause.
  | ListenAgain(String)

/// What happens when an event comes while the code of an earlier one with the same key runs.
pub type Overlap =
  /// Both run, as two keys that are typed.
  | Beside
  /// The second does nothing, as a second click on Add while the note is sent.
  | Once
  deriving (Eq, Debug)

/// What only a draw can do: mark where a part with a key starts and ends, find the place of a
/// state, and say which data the page wants.
pub effect Parts {
  /// Starts the part with `key` inside the one that is drawn.
  fn enter(key: String) -> Unit
  /// Ends the part that was entered last.
  fn leave() -> Unit
  /// The place of the state or load that the code at `at` makes in the part that is drawn.
  fn place(at: String) -> String
  /// The part that is drawn, as its path from the page, such as `/` or `/3`.
  fn here() -> String
  /// Asks for a load. The runner starts it when the request or the round of the place changed.
  fn want(wanted: Wanted) -> Unit
  /// Whether the code of the event with this key runs now.
  fn running(key: String) -> Bool
}

/// What a draw and the code of an event can both read.
pub effect State {
  /// The value of the state at `place`, or `None` while it has its first value.
  fn read(place: String) -> Option[Json]
  /// What was loaded for the place, or `None` before anything was asked.
  fn slot(place: String) -> Option[Slot]
  /// Whether the page hears the stream with this key.
  fn updates(stream: String) -> Updates
}

/// What only the code of an event can do.
pub effect Changes {
  /// Makes the state at `place` what `next` gives for its value now (`None` while it has its first
  /// value). `named` is the change that was sent to a state with named changes (`state_with`).
  fn change(place: String, next: kept fn(Option[Json]) -> Json, named: Option[Json]) -> Unit
  /// Loads the data of `place` again.
  fn reload(place: String) -> Unit
  /// Sends `request`, and waits for its response.
  fn send(request: Request) -> Result[Response, HttpError]
  /// Goes to `address`, as a link does.
  fn go(address: String) -> Unit
}

/// A load that a component wants: the request, how its answer is read, and the stream whose changes
/// it follows.
pub type Wanted = {
  place: String,
  request: Request,
  read: fn(Result[Response, HttpError]) -> Result[Got, CallProblem],
  follows: Option[Follow],
}

/// A value that was loaded, with the version of the service that made it, if it has one.
pub type Got = { value: Json, version: Option[u64] } deriving (Eq, Debug)

/// The stream whose changes a load follows, and how a change is applied to the value: `None` means
/// that only a new load can say what the value is now.
pub type Follow = { stream: Stream, apply: fn(Json, Json) -> Option[Json] }

/// A stream of changes: the request that opens it, and how what is heard on it is read.
pub type Stream = { request: Request, heard: fn(remote.Event) -> Heard[Versioned[Json]] }

/// What the page knows of a load: what it asked last, what came, and the versions of the stream.
pub type Slot = {
  /// The request and the round of the answer that is shown, or of the load that failed.
  asked: String,
  /// Goes up by one for each `reload`, so that the same request is sent again.
  round: i32,
  value: Option[Json],
  problem: Option[CallProblem],
  versions: remote.Live[Json],
} deriving (Eq, Debug)

/// Whether the page hears the changes of a stream.
pub type Updates =
  | Listening
  /// The stream ended (`None`) or broke, and the page listens again in a moment.
  | Paused(Option[CallProblem])
  /// The page does not listen any more, as when it is older than the service.
  | Stopped(CallProblem)
  deriving (Eq, Debug)

/// State that a component keeps between draws. Read it with `now`, in a draw and in the code of an
/// event alike: there it is the value at that moment, also after a wait.
pub type Cell[T] = { place: String, first: T }

/// Code that runs when people use the page and gets a value, as the `on_added` of a form that is
/// given the new note: `fn note_form(on_added: Handler[NoteView]) -> Unit does View`. A component
/// keeps it for its buttons, so it is `kept`.
pub type Handler[T] = kept fn(T) -> Unit does Action

/// Code that runs when people use the page, as the `on_changed` of a row.
pub type Run = kept fn() -> Unit does Action

/// A call of a service: the request, and how its answer is read, as the derived `exchange` of an
/// API gives them.
pub type Call[T, X] = {
  request: Request,
  read: fn(Result[Response, HttpError]) -> Result[T, Problem[X]],
}

/// What `deriving (Remote)` writes as `exchange` for an API, such as `Notes.exchange`: it makes a
/// call of the code of one operation, and reads its answer.
pub type Exchange[T, X, R] = fn(
  kept fn() -> T does (Fail[X], R),
  kept fn(Result[T, Problem[X]]) -> Result[T, Problem[X]],
) -> (Request, fn(Result[Response, HttpError]) -> Result[T, Problem[X]])

/// A stream of changes that the page listens to: the request that opens it, and how what is heard
/// on it is read.
pub type Listen[C] = { request: Request, heard: fn(remote.Event) -> Heard[C] }

/// What `deriving (Remote)` writes as `listen` for an API, such as `Notes.listen`.
pub type Listening[C, R] = fn(
  kept fn() -> remote.Stream[C] does R,
  kept fn(Heard[C]) -> Heard[C],
) -> (Request, fn(remote.Event) -> Heard[C])
```

```ml
/// A state with `first` as its value until it is changed. The same call of `state` gives the same
/// state on every draw: its place is where the call is written (`at`, which the compiler fills in
/// with `caller`), inside the parts that `keyed` marks around it. So a state inside `if` is its
/// own, whatever the other states are. A call that makes a state twice in one part, as a function
/// with state that a `for` draws for each item, is an error that says to draw each item inside
/// `keyed`. A state that a draw does not make is gone, and comes back with `first`.
fn state[T: Encode + Decode](first: T, at: String = caller) -> Cell[T] does Parts

/// The value of the state now.
fn now[T: Decode](cell: Cell[T]) -> T does State

/// Makes the state `value`.
fn set[T: Encode](cell: Cell[T], value: T) -> Unit does Changes

/// Makes the state what `next` gives for its value at this moment, in one step, so that no other
/// change comes between reading and writing it.
fn change[T: Encode + Decode](cell: Cell[T], next: kept fn(T) -> T) -> Unit does Changes

/// The value that `json` holds, which `state` wrote, so that it has the type of the state. A place
/// whose value has another type is a mistake of the library, not of the page.
fn decoded[T: Decode](json: Json, place: String) -> T

/// `top` with `name` inside it: `/` and `form` give `/form`, and `/form` and `Add` give `/form/Add`.
fn inside(top: String, name: String) -> String

/// Draws `body` as the part with `key`, so that the states that it makes are its own: each item of
/// a list is drawn in a part with the key of the item, as `keyed("${note.id}") { note_row(note) }`,
/// and keeps its state when other items come and go. Two parts with the same key in one part are
/// an error.
fn keyed[E](key: String, body: fn() -> Unit does (Parts, E)) -> Unit does Parts, E

/// The call of `body`, which performs one operation of the API of `exchange`.
fn asked[T, X, R](
  exchange: Exchange[T, X, R],
  body: kept fn() -> T does (Fail[X], R),
) -> Call[T, X]

/// Calls the service of an API and waits for the answer: `ask(Notes.exchange) { Notes.add(input) }`
/// gives the note, or why there is none, on the line of the call.
fn ask[T, X, R](
  exchange: Exchange[T, X, R],
  body: kept fn() -> T does (Fail[X], R),
) -> Result[T, Problem[X]] does Changes

/// Sends `call` and waits for it, as `ask` does with a call that is made by hand.
fn wait_for[T, X](call: Call[T, X]) -> Result[T, Problem[X]] does Changes

/// The stream of an operation of an API that gives one: `listen(Notes.listen) { Notes.changes() }`.
fn listen[C, R](
  listening: Listening[C, R],
  body: kept fn() -> remote.Stream[C] does R,
) -> Listen[C]

/// Goes to `address` of the page, from the code of an event.
fn go(address: String) -> Unit does Changes

/// A button that runs `run` when it is pressed. While that code runs, as while it waits for a
/// service, the button cannot be pressed, and a second press does nothing. With `disabled`, it
/// cannot be pressed either.
fn button(
  label: String,
  kind: Kind = Main,
  disabled: Bool = false,
  run: kept fn() -> Unit does Action,
) -> Unit does View

/// A field for one line of text with `value`, and the code that runs for each change of its text.
fn field(
  label: String,
  value: String,
  changed: kept fn(String) -> Unit does Action,
) -> Unit does View

/// A field for several lines of text, as `field`.
fn long_field(
  label: String,
  value: String,
  changed: kept fn(String) -> Unit does Action,
) -> Unit does View

/// A field for one line that is not shown, such as a password, as `field`.
fn secret_field(
  label: String,
  value: String,
  changed: kept fn(String) -> Unit does Action,
) -> Unit does View

/// The code that runs for each change of the text of the element that is open, such as a search
/// box made of elements of `Page`.
fn on_input(changed: kept fn(String) -> Unit does Action) -> Unit does View

/// A link to `address` of the page. The page goes there without loading again, and the browser's
/// back button comes back.
fn link(label: String, address: String) -> Unit does View
```

## `ui/data`
Data that a component loads from a service when it appears, and that stays current.

`load` loads once for each request: when the request changes, because the component made it from
a state that changed, the newer one is loaded and the answer of an older one is dropped. `live`
also follows a stream of changes, and puts the changes and the loads together in the order in
which the service made them, with the versions of `std/remote`. A server draws the first page
with what it loaded, and the page starts from the same answers without loading again.

```ml
/// Data that a component loads, read with `now`.
pub type Data[T] = { place: String }

/// What the page has of the data.
pub type Load[T] =
  /// Nothing came yet.
  | Loading
  | Loaded(T)
  /// The data could not be loaded, for this reason. `reload` asks again.
  | Failed(CallProblem)
  deriving (Eq, Debug)
```

```ml
/// The data that `body` asks the service of `exchange` for, as `load(Notes.exchange) {
/// Notes.stats() }`, loaded when the component appears and whenever the request changes. Like a
/// state, it is found by where `load` is called (`at`).
fn load[T: Encode + Decode, R](
  exchange: Exchange[T, Never, R],
  at: String = caller,
  body: kept fn() -> T does (Fail[Never], R),
) -> Data[T] does Parts

/// The data of `call`, as `load` gives it, for a call that is made by hand.
fn load_call[T: Encode + Decode](
  call: Call[T, Never],
  at: String = caller,
) -> Data[T] does Parts

/// The data that `body` asks for, as `load` gives it, kept current with the changes of `changes`:
/// `apply` gives the value after a change, or `None` when only a new load can say it, which `live`
/// then starts. A change that was made before the value that was loaded is not applied twice, and
/// one that comes before the value waits for it.
fn live[T: Encode + Decode, C: Encode + Decode, R](
  exchange: Exchange[Versioned[T], Never, R],
  changes: Listen[Versioned[C]],
  apply: kept fn(T, C) -> Option[T],
  at: String = caller,
  body: kept fn() -> Versioned[T] does (Fail[Never], R),
) -> Data[T] does Parts

/// `changes` with its values as JSON, so that the runner holds the streams of every type alike.
fn stream[C: Encode](changes: Listen[Versioned[C]]) -> Stream

/// What the page has of the data now.
fn now[T: Decode](data: Data[T]) -> Load[T] does State

/// Loads the data again, from the code of an event, as after the service was down.
fn reload[T](data: Data[T]) -> Unit does components.Changes

/// Whether the page hears the changes of `changes` now.
fn updates[C](changes: Listen[C]) -> Updates does State

/// The key of a request: what tells two loads or two streams apart.
fn key_of(request: Request) -> String
```

## `ui/flow`
A flow: the code of one event of a page, written as code that waits, from the click to the last
change of the page.

The runner of the page runs each flow in a task of its own. The flow changes the state of the
page with `change`, which gets the state as it is at that moment, because other events change it
while the flow waits, and it waits for a call on the line where the call is made.

A handler clause cannot keep `resume` for later (EFF-14), but it may wait before it calls it.
So the runner answers `send` in the clause: it sends the request, waits for the response, and
resumes the flow with it. A test does not wait: `finished` runs a flow to its end, and `answered`
runs one until it waits for an answer that the test did not give, starting again from the
beginning each time.

```ml
/// What a flow may do: change the state of the page, and send a request and wait for its answer.
pub effect Flow[S] {
  /// Gives `change` the state as it is now, and makes the state what `change` gives. Gives the
  /// second part of what `change` gives, so a flow can learn something from the state in the same
  /// step. A step is whole: nothing else changes the state between reading and changing it.
  fn decide[T](change: kept fn(S) -> (S, T)) -> T
  /// Sends `request`, and waits for its response.
  fn send(request: Request) -> Result[Response, HttpError]
}

/// Where a flow is, for a test: the state, and the request that the flow waits for, or `None`
/// when it ended.
pub type Point[S] = { state: S, waiting: Option[Request] }
```

```ml
/// Makes the state what `change` gives for the state as it is now.
fn change[S](change: kept fn(S) -> S) -> Unit does Flow[S]

/// The state after `body` ran to its end, with its requests sent with `Http`.
fn finished[S](state: S, body: fn() -> Unit does Flow[S]) -> S does Http

/// Runs `body` from `state`, with `answers` as the responses to its requests, one after another,
/// until it waits for one more or ends. So a test sees the state between a click and the answer,
/// and the next request. The flow starts from the beginning for each call: it is a value.
fn answered[S](
  state: S,
  body: fn() -> Unit does Flow[S],
  answers: Array[Result[Response, HttpError]],
) -> Point[S]

/// `answered`, where `meanwhile` changes the state just before the last answer comes, as another
/// event would while the flow waits.
fn answered_while[S](
  state: S,
  body: fn() -> Unit does Flow[S],
  answers: Array[Result[Response, HttpError]],
  meanwhile: fn(S) -> S,
) -> Point[S]
```

## `ui/html`
What a page consists of. `Event` is the type of what its elements hold for the moment when people
use them; for components it is `Event` of `ui/components`.

```ml
pub type Html[Event] =
  | Text(String)
  | Element { name: String, attributes: Array[Attribute[Event]], children: Array[Html[Event]] }

/// What an element of `Html` has besides its name and children: an ordinary attribute, a flag, an
/// event, or the key that names the item of a list that the element shows.
pub type Attribute[Event] =
  | Property { name: String, value: String }
  /// Something that is either there or not, such as `disabled`.
  | Flag { name: String, is_on: Bool }
  | OnClick(Event)
  /// Gives the event for the new text of a field each time people change it.
  | OnInput(fn(String) -> Event)
  /// Which item of a list the element shows. It is not written into HTML; the page uses it to
  /// keep the element of the same item when the list changes.
  | Key(String)
```

```ml
/// The page as HTML text, without what happens on a click or on typing. A test compares it, or
/// looks for a part of it.
fn render[Event](page: Html[Event]) -> String

/// The text inside of a part of the page, without the elements.
fn text_of[Event](page: Html[Event]) -> String

/// The event of a click on the first button with the text `label`, as a test that
/// presses it would see it. `None` if there is no such button, or it is disabled.
fn click[Event](page: Html[Event], label: String) -> Option[Event]

/// The event of typing `content` into the first field with the class `name`.
fn type_into[Event](page: Html[Event], name: String, content: String) -> Option[Event]
```

## `ui/intent`
A screen said in words of intent instead of elements: a section with a title, a field with a
label, an action that people can take. The effect `Ui` says only what is there; a design
decides what it looks like, by handling `Ui` with elements of `Page`. `plain` and `compact` are
two such designs, and `terminal` is a handler that writes lines of text instead.

A view MAY use both effects, `does Ui[Event], Page[Event]`: elements of `Page` then stand between
the parts of `Ui`, in the order in which the view emits them. A design handles only `Ui`, so
those elements pass through it.

```ml
/// How much an action stands out.
pub type Kind =
  /// The action that the part is for, such as Add in a form.
  | Main
  | Plain
  /// An action that loses something, such as Delete.
  | Danger
  deriving (Eq, Debug)

/// A part that has other parts inside: what comes until its `end` is inside it.
pub type Part =
  /// The whole screen, with its title.
  | Screen(String)
  /// A group with a title, such as a form.
  | Section(String)
  /// Rows of the same kind, such as the notes.
  | List
  /// One row of a `List`. The key says which item it shows, as `page.key` does, and the title is
  /// its heading.
  | Row { key: String, title: String }
  /// Actions that belong together, side by side.
  | Actions
  deriving (Eq, Debug)

/// How much text a field takes.
pub type Size =
  | OneLine
  | Long
  /// One line that nobody can read over a shoulder, as a password.
  | Secret

/// A part without parts inside.
pub type Piece[Event] =
  /// A field for text. `on_change` gives the event for the new text.
  | Field { label: String, value: String, size: Size, on_change: fn(String) -> Event }
  /// A button. Without an event it is there but cannot be used now, as while a form is sent.
  | Action { label: String, kind: Kind, on_press: Option[Event] }
  /// A line of ordinary text.
  | Line(String)
  /// What the screen is doing or why it is empty, such as "Loading notes...".
  | State(String)
  /// Something that went wrong, for people to read.
  | Problem(String)

/// What a screen says in words of intent. A design handles it and draws the parts on a page.
pub effect Ui[Event] {
  fn begin(part: Part) -> Unit
  fn end() -> Unit
  fn show(piece: Piece[Event]) -> Unit
}
```

```ml
/// A whole screen with `title` and `body` inside it.
fn screen[Event, E](
  title: String,
  body: fn() -> Unit does (Ui[Event], E),
) -> Unit does Ui[Event], E

/// A group with `title` and `body` inside it.
fn section[Event, E](
  title: String,
  body: fn() -> Unit does (Ui[Event], E),
) -> Unit does Ui[Event], E

/// Rows of the same kind, with `body` giving the rows.
fn list[Event, E](body: fn() -> Unit does (Ui[Event], E)) -> Unit does Ui[Event], E

/// One row of a list with `key`, `title`, and `body` inside it.
fn row[Event, E](
  key: String,
  title: String,
  body: fn() -> Unit does (Ui[Event], E),
) -> Unit does Ui[Event], E

/// Actions that belong together, side by side, with `body` giving them.
fn actions[Event, E](body: fn() -> Unit does (Ui[Event], E)) -> Unit does Ui[Event], E

/// A field for one line of text, with its label, value, and change event.
fn field[Event](
  label: String,
  value: String,
  on_change: kept fn(String) -> Event,
) -> Unit does Ui[Event]

/// A field for several lines of text, with its label, value, and change event.
fn long_field[Event](
  label: String,
  value: String,
  on_change: kept fn(String) -> Event,
) -> Unit does Ui[Event]

/// A field for one line that is not shown, such as a password.
fn secret_field[Event](
  label: String,
  value: String,
  on_change: kept fn(String) -> Event,
) -> Unit does Ui[Event]

/// A button that people can press, which gives `on_press`.
fn action[Event](label: String, kind: Kind, on_press: Event) -> Unit does Ui[Event]

/// An action that is there but cannot be used now.
fn waiting[Event](label: String, kind: Kind) -> Unit does Ui[Event]

/// A line of ordinary text.
fn line[Event](content: String) -> Unit does Ui[Event]

/// What the screen is doing or why it is empty.
fn state[Event](content: String) -> Unit does Ui[Event]

/// Something that went wrong, for people to read.
fn problem[Event](message: String) -> Unit does Ui[Event]

/// The name of a field with `label`, for its attribute `name` and for tests: `"New title"` gives
/// `"new-title"`.
fn name_of(label: String) -> String
```

## `ui/markup`
The handler of `Page` that writes HTML text while the view runs, without a tree in between and
without a browser, so that a server can send a page that is complete before its script runs.

Handlers of events and keys are left out: they need the script. The field `textarea` has its
text as content, because the attribute `value` means nothing there in HTML.

```ml
/// `content` with the characters that mean something in HTML text as references.
fn escaped_text(content: String) -> String

/// `content` for an attribute value between double quotes.
fn escaped_value(content: String) -> String

/// The HTML text of what `body` emits.
fn markup[Event, E](body: fn() -> Unit does (Page[Event], E)) -> String does E
```

## `ui/named`
State with named changes: the component says what happened, as `Title("Tea")`, and one pure
function says what each change does to the state. A test then lists the changes by name, and
the function is tested on its own, without a page.

```ml
import ui/components with View, field
import ui/named with state_with

type Form = { title: String } deriving (Codec)
type Change = | Title(String) deriving (Codec)

fn edited(form: Form, change: Change) -> Form {
  match change {
    Title(title) => { form with title }
  }
}

fn form() -> Unit does View {
  let form = state_with(Form { title: "" }, edited)
  field("Title", form.now().title, fn(title) form.send(Title(title)))
}
```

```ml
/// A state of type `T` that changes with values of type `C`.
pub type Named[T, C] = { cell: Cell[T], apply: fn(T, C) -> T }
```

```ml
/// A state as `components.state` gives it, found by where `state_with` is called (`at`), which
/// `send` changes with `apply`.
fn state_with[T: Encode + Decode, C](
  first: T,
  apply: kept fn(T, C) -> T,
  at: String = caller,
) -> Named[T, C] does Parts

/// The value of the state now.
fn now[T: Decode, C](named: Named[T, C]) -> T does State

/// Changes the state with `change`, applied to its value at this moment, in one step. The change is
/// recorded with its name.
fn send[T: Encode + Decode, C: Encode](named: Named[T, C], change: C) -> Unit does Changes
```

## `ui/page`
A page that is emitted instead of returned. A view says what is on the page, one element after
another, through the effect `Page`; it gives back nothing. Whoever handles `Page` decides what
that means: `tree` collects the elements into an `Html` value, `markup` writes HTML text, and
`ui/screen` shows them in the browser.

An element is a function that takes a body, written as a block after the call. The attributes and
the events in the body belong to the element around them, so there are no lists, and a condition
is an `if`:

```ml
import ui/page with Page, button, class, disabled, on_click, text

type Message = | Add

fn add(is_adding: Bool) -> Unit does Page[Message] {
  button {
    class("add")
    on_click(Add)
    if is_adding { disabled() }
    text("Add")
  }
}
```

The attributes of an element come before its first child. Every handler of this library stops
with a panic at an attribute after a child, so that HTML text can be written while the view
runs.

```ml
/// What a view can say. Only these four operations exist: the words below are ordinary functions.
pub effect Page[Event] {
  /// Starts the element `name`. What comes until the next `close` is inside it.
  fn open(name: String) -> Unit
  /// Ends the element that was opened last.
  fn close() -> Unit
  /// Gives the element that is open an attribute, a handler of an event, or a key.
  fn attribute(attribute: Attribute[Event]) -> Unit
  /// Puts text into the element that is open.
  fn text(content: String) -> Unit
}
```

```ml
/// The element `name` with what `body` emits inside it.
fn element[Event, E](
  name: String,
  body: fn() -> Unit does (Page[Event], E),
) -> Unit does Page[Event], E

/// A `div` element with `body` inside it.
fn div[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `span` element with `body` inside it.
fn span[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `p` element with `body` inside it.
fn p[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `h1` element with `body` inside it.
fn h1[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `h2` element with `body` inside it.
fn h2[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// An `ul` element with `body` inside it.
fn ul[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `li` element with `body` inside it.
fn li[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `button` element with `body` inside it.
fn button[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `label` element with `body` inside it.
fn label[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A `section` element with `body` inside it.
fn section[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A field for one line of text. Its body has only attributes.
fn input[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// A field for several lines of text. Its text is the attribute `value`, not a child.
fn textarea[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Unit does Page[Event], E

/// Puts text into the element that is open.
fn text[Event](content: String) -> Unit does Page[Event]

/// Any attribute with a value, such as `attribute("lang", "en")`.
fn attribute[Event](name: String, value: String) -> Unit does Page[Event]

/// Gives the element that is open the class `name`.
fn class[Event](name: String) -> Unit does Page[Event]

/// Gives the element that is open the placeholder `text`.
fn placeholder[Event](text: String) -> Unit does Page[Event]

/// The text in a field. The page shows it even after people have typed into the field.
fn value[Event](text: String) -> Unit does Page[Event]

/// Turns the element off. Where it is on, the view leaves this out: `if busy { disabled() }`.
fn disabled[Event]() -> Unit does Page[Event]

/// Gives the element that is open the event `event` for a click.
fn on_click[Event](event: Event) -> Unit does Page[Event]

/// Gives the event for the new text of a field each time people change it.
fn on_input[Event](event: kept fn(String) -> Event) -> Unit does Page[Event]

/// Says which item of a list this element shows, such as the id of a note. When the list changes,
/// the page keeps the element of each key, with its focus and the text that people typed, and
/// removes or moves only the others. The keys of the children of one element differ.
fn key[Event](name: String) -> Unit does Page[Event]

/// Elements that have no children and no end tag in HTML.
fn is_void(name: String) -> Bool

/// The text of the panic for an attribute that comes after a child of `element`.
fn late(element: String) -> String
```

## `ui/plain`
A plain design for `Ui`: a title above each section, a label above each field, and the
classes that `examples/notes_components/index.html` styles.

```ml
/// Shows what `body` says with `Ui` as elements of `Page`. The elements that `body` emits itself
/// pass through, in their place.
fn design[Event, E](
  body: fn() -> Unit does (Ui[Event], Page[Event], E),
) -> Unit does Page[Event], E
```

## `ui/render`
What an app of components shows, without a browser: its elements, its HTML, and its first page,
which a server writes with `first_page`. `ui/screen` runs the same app in the browser.

```ml
/// One draw of a session: the elements, and what the components asked for.
pub type Shown = { nodes: Array[Html[Event]], drawing: Drawing }

/// The first page of a page, written by a server: the HTML of the container of the page, which is
/// the element with the id `app`, and the element `script` with the answers to its first calls,
/// which goes after the container.
pub type FirstPage = { content: String, answers: String }
```

```ml
/// Draws `current`, and gives the session after the draw.
fn shown(app: Routes, current: Session) -> (Session, Shown)

/// The HTML text of what `current` shows.
fn written(app: Routes, current: Session) -> String

/// What `current` shows as lines of text, as `terminal` writes the words of `Ui`. The text of an
/// element of `Page` is a line of its own, and the rest of the element is left out.
fn lines(app: Routes, current: Session) -> Array[String]

/// The code of an event as a flow of the session: each change and each read is a step of the
/// loop, and a call waits for its answer in the task of the flow. With `Once`, the code does
/// nothing while the code of the same key runs, and the session knows that it runs.
fn as_flow(
  key: String,
  overlap: Overlap,
  run: kept fn() -> Unit does Action,
) -> fn() -> Unit does Flow[Session]

/// The flow that does a load and puts what came into the session.
fn loading(pending: Pending) -> fn() -> Unit does Flow[Session]

/// How many loads `settled` answers at most, so that a page whose loads never end cannot keep its
/// first page from being written. The loads after them are left for the page.
fn most_first_calls() -> usize

/// The session after the loads of its first draws, each answered by `answer` at once, until no
/// load is left that `answer` answers, or `most_first_calls()` were answered. A server calls it
/// for the first page, and the page again with the answers that the server wrote into it, so that
/// both end with the same session.
fn settled[E](
  app: Routes,
  start: Session,
  answer: fn(Request) -> Option[Response] does E,
) -> Session does E

/// The first page of `address`, written by a server: the HTML of the page after its first loads,
/// and the answers that the page needs to start from the same session without loading them again.
/// Only `GET` is answered, because a page that is loaded changes nothing (PRG-21).
fn first_page[E](
  app: Routes,
  address: String,
  answer: fn(Request) -> Option[Response] does E,
) -> FirstPage does E

/// `call`, which a server sends to its own API for the first page, with the headers `cookie` and
/// `authorization` of `page`, the request for the page: so `Caller` of `std/remote` (PRG-22) sees
/// whoever asked for the page, and the first page shows what that person may see.
fn sent_by(page: Request, call: Request) -> Request
```

## `ui/requests`
The requests of a page and the streams that it keeps open, as `ui/screen` sends them. This part
needs nothing that only a browser has.

```ml
/// How long the page waits for the answer to a request.
fn waiting_time() -> Duration
```

## `ui/routes`
The pages of an app and their addresses, as a value: no file has to have a name or a place for
it.

```ml
import ui/components with View
import ui/intent
import ui/routes with Routes, route, route_with

fn notes_page() -> Unit does View { intent.line("All notes") }

fn note_page(id: i32) -> Unit does View { intent.line("Note ${id}") }

fn app() -> Routes {
  routes.routes([
    route("/", notes_page),
    route_with("/notes/:id", fn(text) (try i32.parse(text)).ok(), note_page),
  ])
}
```

The browser, the first page of a server, and a test find the page of an address with the same
value. Each address is a component of its own, so a page that is left and visited again starts
fresh, and so does the page of another note.

```ml
/// One page: the function that gives the view of an address, or `None` if the address is not this
/// page's.
pub type Route = { pattern: String, view: fn(String) -> Option[fn() -> Unit does View] }

/// All pages of an app, with the pattern of the address of each one.
pub type Routes = { all: Array[Route] }
```

```ml
/// The pages `all`, in their order: the first page whose pattern fits an address shows it.
fn routes(all: Array[Route]) -> Routes

/// The page `view` at exactly `address`, such as `/`.
fn route(address: String, view: kept fn() -> Unit does View) -> Route

/// The page `view` at the addresses of `pattern`, which has one part that starts with `:`, as
/// `/notes/:id`. `read` gives the value of that part, or `None` if the text is not one, and the
/// page gets it: `route_with("/notes/:id", note_id, note_page)` with `note_page(id: i32)`.
fn route_with[P](
  pattern: String,
  read: kept fn(String) -> Option[P],
  view: kept fn(P) -> Unit does View,
) -> Route

/// The view of `address`, or a page that says that there is none. The query is not part of it.
fn view_of(routes: Routes, address: String) -> fn() -> Unit does View

/// Whether some page has `address`, so that a server knows which addresses are pages.
fn has(routes: Routes, address: String) -> Bool
```

## `ui/screen`
Runs an app of components in the browser, with `run`. `ui/render` writes the same app without a
browser.

One loop owns the session. Each event of the page starts its code as a flow (`ui/flow`) in a
task of its own, and each step of a flow is a change that the loop applies to the session as it
is at that moment. After each one, the loop draws the page again, starts the loads that the
draw wants, and keeps open the streams that the loads follow.

```ml
/// How long a stream that ended or broke waits before it listens again, in milliseconds.
fn pause_ms() -> i32

/// Shows the app of `app` in the page, at the address of the page. A page that a server wrote with
/// `first_page` is taken over: the loads that the server did are answered from the page, and its
/// elements stay.
fn run(app: Routes) -> Unit does IO, Http, Async
```

## `ui/session`
Everything that the components of a page keep, as one value, and the changes that make one such
value from another.

A draw only reads the session: `drawn` handles `Parts` and `State` while the components run, and
gives back what they asked for. Everything else is a `Change`, a plain value, that `applied`
applies with pure functions and writes into the log of the session. So a test lists the
changes of a session, and the same changes on the same draws give the same session.

```ml
/// What the components of a page keep.
pub type Session = {
  /// The address of the page that is shown, such as `/notes/3`.
  address: String,
  /// The states that were changed, by place. A state that is not here has its first value.
  cells: Map[String, Json],
  /// What was loaded, by place.
  slots: Map[String, Slot],
  /// The streams that do not listen as usual, by key.
  streams: Map[String, Updates],
  /// The places of the states and loads that the last draw made.
  places: Array[String],
  /// The keys of the events whose code runs.
  running: Array[String],
  /// How the loads of the last draw apply the changes of their streams.
  follows: Array[Watch],
  /// The request and round that the last draw wants for each load, by place. An answer for another
  /// one, as for a search that was typed before the last one, is dropped.
  wanted: Map[String, String],
  /// The changes, oldest first.
  log: Array[Change],
}

/// A load that follows a stream: its place, the key of the stream, and how a change is applied.
pub type Watch = { place: String, stream: String, apply: fn(Json, Json) -> Option[Json] }

/// One change of a session.
pub type Change =
  /// The state at `place` is now `value`. `named` is the change that was sent, for `state_with`.
  | Set { place: String, value: Json, named: Option[Json] }
  /// The load at `place`, for the request and round `asked`, came.
  | Loaded { place: String, asked: String, got: Result[Got, CallProblem] }
  /// The load at the place is to be done again.
  | Reload(String)
  /// The page heard something on the stream with this key.
  | Streamed { stream: String, heard: Heard[Versioned[Json]] }
  /// The page listens to the stream with this key again.
  | ListenAgain(String)
  /// The page shows another address.
  | Went(String)
  /// The code of the event with this key started.
  | Began(String)
  /// The code of the event with this key ended.
  | Finished(String)
  /// The last draw did not make the states and loads at these places, which are gone.
  | Forgot(Array[String])
  deriving (Eq, Debug)

/// What the components asked for while they were drawn.
pub type Drawing = {
  wanted: Array[Wanted],
  /// The places of the states and loads that the draw made, in their order.
  places: Array[String],
}

/// A load that is to be done: what the components want, with the request and round it answers.
pub type Pending = { load: Wanted, asked: String }

/// A stream that the page wants open, with its key.
pub type Open = { key: String, stream: Stream }
```

```ml
/// The session of a page at `address` that has just started.
fn start(address: String) -> Session

/// `session` after `change`, with the change in the log. A change of a state that the last draw did
/// not make is dropped, as from the code of an event that ended after its row was deleted, and so
/// is a load that the last draw does not want.
fn applied(session: Session, change: Change) -> Session

/// Runs `body`, the components of the page, as one draw of `session`, with the page as the part
/// `root`: every place is found from it.
fn drawn[E](
  session: Session,
  root: String,
  body: fn() -> Unit does (Parts, State, E),
) -> Drawing does E

/// `session` after `drawing`: the states and loads that the draw did not make are forgotten, and
/// the loads that follow a stream are known.
fn redrawn(session: Session, drawing: Drawing) -> Session

/// The loads of `drawing` whose request or round is not the one that was answered last.
fn pending(session: Session, drawing: Drawing) -> Array[Pending]

/// The streams that the loads of `drawing` follow and that listen now, once each.
fn streams(session: Session, drawing: Drawing) -> Array[Open]

/// The streams that wait to listen again.
fn paused(session: Session) -> Array[String]

/// A change as a line for people, as a test prints the log.
fn said(change: Change) -> String
```

## `ui/terminal`
A handler of `Ui` that does not use `Page`: it writes the screen as lines of text, as a
terminal would show it. A view that also emits elements of `Page` cannot run here, and the
compiler says so.

```ml
/// The lines that `body` says, with two spaces for each part with a title that they are in. The
/// actions of one `Actions` part are on one line.
fn lines[Event](body: fn() -> Unit does Ui[Event]) -> Array[String]
```

## `ui/tree`
The handler of `Page` that collects what a view emits into `Html` values. Tests use it with
`html.render`, `html.click`, and `html.type_into`, and the browser shows its result.

```ml
/// The elements that `body` emits at the top, in their order. The clauses change the arrays in the
/// stack in place (`design/decisions/0022-arrays-changed-in-place.md`).
fn nodes[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Array[Html[Event]] does E

/// What `body` emits as one value: the node itself if it emits exactly one, otherwise a `div`
/// around all of them, so that this never fails. `nodes` gives what a page really has at the top,
/// without the `div`: `markup` writes the same nodes, and `ui/screen` shows them in the page.
fn tree[Event, E](body: fn() -> Unit does (Page[Event], E)) -> Html[Event] does E
```

## `ui/visit`
A page of components in a test, used as a person uses it: open an address, type into a field,
press a button, follow a link, and read what the page shows. Every call is sent with `Http`, so
a test answers them with a pretend service, as with `http.answered`. Nothing waits: the code
of an event and every load that the page wants run to their end before the call returns, and
`halfway` stops the code of an event at a call that has no answer yet.

The session keeps the log of its changes, which `changes` gives as lines.

```ml
/// A page in a test: the app, the session, and what the page shows.
pub type Visit = { app: Routes, current: Session, shown: Shown }

/// Where the code of an event stopped: the page there, and the call that it waits for.
pub type Halfway = { visit: Visit, waiting: Option[Request] }
```

```ml
/// Runs `body` with `Http` for a page that calls no service: every request is a panic that names it.
fn without_calls[T, E](body: fn() -> T does (Http, E)) -> T does E

/// The page at `address` after its first draw and every load that it wants.
fn open(app: Routes, address: String) -> Visit does Http

/// The page as HTML text, without what happens on a click or on typing.
fn written(visit: Visit) -> String

/// The text of the page, without the elements.
fn text(visit: Visit) -> String

/// The page as lines of text, as a terminal shows it (`render.lines`).
fn lines(visit: Visit) -> Array[String]

/// Whether the page shows `content` somewhere in its text.
fn shows(visit: Visit, content: String) -> Bool

/// `visit` after a press on the first button `label` that can be pressed.
fn click(visit: Visit, label: String) -> Visit does Http

/// `visit` after a press on the button `label` inside the element with the key `key`, such as the
/// row of one note.
fn click_in(visit: Visit, key: String, label: String) -> Visit does Http

/// `visit` after `content` was typed into the field `label`, or the one with the class `label`.
fn type_into(visit: Visit, label: String, content: String) -> Visit does Http

/// `type_into` for the field inside the element with the key `key`.
fn type_in(visit: Visit, key: String, label: String, content: String) -> Visit does Http

/// `visit` after a click on the link `label`.
fn follow(visit: Visit, label: String) -> Visit does Http

/// `visit` after the browser went back or forward to `address`.
fn back_to(visit: Visit, address: String) -> Visit does Http

/// `visit` after the page heard `heard` on the stream of `changes`.
fn hear[C: Encode](
  visit: Visit,
  changes: Listen[Versioned[C]],
  heard: Heard[Versioned[C]],
) -> Visit does Http

/// `visit` after the stream of `changes` listens again, as after its pause.
fn listen_again[C](visit: Visit, changes: Listen[C]) -> Visit does Http

/// Presses the button `label` and runs its code with `answers` as the answers to its calls, one
/// after another, until it waits for one more or ends. So a test sees the page between a press
/// and the answer. The loads that follow are not done.
fn halfway(
  visit: Visit,
  label: String,
  answers: Array[Result[Response, HttpError]],
) -> Halfway

/// `halfway`, where `meanwhile` changes the session just before the last answer comes, as another
/// event would while the code waits.
fn halfway_while(
  visit: Visit,
  label: String,
  answers: Array[Result[Response, HttpError]],
  meanwhile: fn(Session) -> Session,
) -> Halfway

/// The changes of the session so far, oldest first, as lines for people. A place is written as its
/// part and the number of the place in that part, in the order in which the last draw made them,
/// as `/#0` and `/3#1`, so that a line does not change when the code of the page moves. A place
/// that the last draw did not make comes after those, in the order in which the log names it.
fn changes(visit: Visit) -> Array[String]

/// The value of the state at `place`, or `None` while it has its first value.
fn state_at[T: Decode](visit: Visit, place: String) -> Option[T]

/// The value of the state of type `T` in the part `part`, such as `/` for the page or `/3` for the
/// part with the key `3`, or `None` while it has its first value. A part with two changed states of
/// that type is a mistake of the test.
fn state_in[T: Decode](visit: Visit, part: String) -> Option[T]

/// The requests of the streams that the page wants open now.
fn listening(visit: Visit) -> Array[Request]
```
