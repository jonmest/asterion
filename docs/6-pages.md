# The library for pages

Each public type, effect, and function of `std/web/page`, which a page is written with, and of the three modules beside it: `browser` runs a page, `server` writes it in a service, and `visit` uses it in a test. [Start](0-start.md) makes a page with them, and part 8 of [the language](1-language.md) explains them. A function of the module of a type is called on a value (`[EXP-39]`).

This page is generated from `stdlib/src/web/page/` by `cargo xtask codegen`. Do not edit it.

## `std/web/page`
Pages: functions that say what is there now, and code that runs when people use it.

```ml
import std/web/page (View, button, h1, p, state, text)

fn counter() -> Unit does View {
  let count = state(0)
  h1 { text("Counter") }
  p { text("${count.get()} clicks") }
  button("Click") { count.update(fn(old) old + 1) }
}
```

A function that draws has the effect `View`. It runs again after each change, and changes nothing
itself. The code of a button, a form, or a key has the effect `Action`: it changes states, asks a
service, and waits on the line where it waits.

`browser.run` of `std/web/page/browser` shows the pages of an app, `std/web/page/server` writes
the first page of each in a service, and `std/web/page/visit` uses them in a test.

### What is on the page

```ml
/// The heading of the page. A page has one, which is read aloud when it appears.
fn h1[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The heading of a section.
fn h2[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The heading of a part of a section.
fn h3[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A paragraph.
fn p[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Puts text into the element that is open.
fn text(content: String) -> Unit does View

/// A link to `address` with anything in it, such as a picture; `link` has only text. The page goes to
/// an address of the app without loading again, and the browser loads every other one. A link to the
/// page that is shown has `aria-current`, so a style can show where people are.
fn a[E](
  address: String,
  class: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A picture. `alt` says what is on it for people who do not see it, and is empty for one that only
/// decorates.
fn img(address: String, alt: String, class: String = "") -> Unit does View

/// A list. `each` draws its items.
fn ul[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A list with numbers.
fn ol[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// An item of a list.
fn li[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Text that matters more than what is around it.
fn strong[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Text that is stressed.
fn em[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A part of a text without a meaning of its own, for `class`.
fn span[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A part of a page without a meaning of its own, for `class`.
fn div[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A part of a page with a heading.
fn section[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// What stands at the top of a page or a section.
fn header[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// What stands at the bottom of a page or a section.
fn footer[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The links that lead around.
fn nav[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Text whose spaces and lines are shown as they are.
fn pre[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A table, with `thead` and `tbody` in it.
fn table[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The rows of a table with the headings of the columns.
fn thead[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The rows of a table.
fn tbody[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A row of a table.
fn tr[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The heading of a column or a row.
fn th[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A cell of a table.
fn td[E](
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// A field without a label of its own. `field` has one, which people need to know what it is for.
fn input[E](
  kind: String = "text",
  class: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// The element `name` of HTML, for those that have no function of their own, such as
/// `element("details")`, or `element("main")`, whose name every program uses itself. A `script` and a
/// `style` belong into `index.html`: drawing one is a panic.
fn element[E](
  name: String,
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// An element whose attributes the page updates, while leaving what is inside it untouched for
/// scripts outside the page, such as a custom element, a text editor, or a canvas. Use `attribute`
/// to pass values in and `on_event` to hear events back.
fn foreign_element[E](
  name: String,
  class: String = "",
  id: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Gives the element that is open an attribute, such as `attribute("lang", "en")`, or `attribute("hidden",
/// "")` for one without a value. An address that is code, such as `javascript:alert(1)` in
/// `href`, becomes `about:invalid`. An attribute whose value is code, such as `onclick`, is a panic:
/// `on_click` and the functions beside it are for that.
fn attribute(name: String, value: String) -> Unit does View

/// The code that runs when a person clicks the element that is open. While it waits, another click
/// does nothing. A keyboard reaches only a `button` and a link.
fn on_click(at: String = caller, run: Run) -> Unit does View

/// The code that runs for each change of the text of the field that is open.
fn on_input(at: String = caller, run: Handler[String]) -> Unit does View

/// The code that runs when a person ticks the box that is open, or takes the tick away.
fn on_check(at: String = caller, run: Handler[Bool]) -> Unit does View

/// The code that runs when a person presses `key` while the focus is inside of the element that is
/// open: `on_key("Escape") { is_editing.set(false) }`. It also runs while the focus is nowhere, as after
/// another page appeared, unless the element is in an item of `each` or in `keyed`. A key has the name
/// that browsers give it, such as `Enter`, `Escape`, `ArrowDown`, `F2`, or `k`, with `Control+`, `Alt+`, `Shift+`,
/// and `Meta+` before it for those that are held, in this order: `Control+Enter`. Of several elements
/// with the same key, the innermost one runs its code. A letter that a person types into a field is
/// only text.
fn on_key(key: String, at: String = caller, run: Run) -> Unit does View

/// The code that runs when the focus goes from the inside of the element that is open to something
/// outside, as when a person goes on to another field.
fn on_leave(at: String = caller, run: Run) -> Unit does View

/// The code that runs when a script outside the page dispatches a `CustomEvent` with `name` on the
/// element that is open, giving its `detail` as text to `run`.
fn on_event(name: String, at: String = caller, run: Handler[String]) -> Unit does View
```

### What people press, type into, and choose from

```ml
/// How much a button matters.
pub type ButtonKind =
  /// What most people do next.
  | Main
  | Plain
  /// What cannot be undone.
  | Danger
  deriving (Eq, Debug)

/// What a field for one line is for. A browser helps with it: it shows a keyboard with the right keys
/// or a calendar, and fills in what it knows. The value is always the text that is there.
pub type FieldKind =
  | Text
  | Email
  | Username

  /// The password of an account that is there.
  | Password
  | NewPassword

  /// A number, with the text of it as people type it: `1,5` stays `1,5`.
  | Number

  /// A day as `2027-01-31`, which `Date` reads.
  | Date

  /// A time of the day as `13:45`.
  | TimeOfDay
  | Search
  | Phone
  | WebAddress
  deriving (Eq, Debug)

/// What only the inside of a `form` can do.
pub effect Form {
  /// Whether the code of the form runs.
  fn is_sending() -> Bool
}
```

```ml
/// A button that runs `run` when it is pressed. While that code runs, as while it waits for a
/// service, a second press does nothing, and the button has `aria-busy` and keeps the focus. That is
/// so for the button that is written at this place, also if its label changes meanwhile, as from
/// `Save` to `Saving...`. With `disabled`, it cannot be pressed.
///
/// If `run` fails, the reason stands after the button until it is pressed again:
/// `button("Delete") { with notes_api.at(remote.here); Notes.delete(id)?? }`.
fn button[X: Display, Y: Display](
  label: String,
  kind: ButtonKind = Plain,
  disabled: Bool = false,
  at: String = caller,
  run: kept fn() -> Unit does (Action, Fail[X], Fail[Y]),
) -> Unit does View

/// A link with the text `label`. The page goes to an address of the app without loading again, and
/// the browser loads every other one. An address that is code, such as `javascript:alert(1)`, leads
/// nowhere.
fn link(label: String, address: String, class: String = "") -> Unit does View

/// A field for one line of text, with the label that people and tests find it by. `hint` says below
/// it what to type, and `problem` why the value is refused, which a field of a draft says itself.
fn field(
  label: String,
  state: State[String],
  kind: FieldKind = Text,
  placeholder: String = "",
  hint: String = "",
  problem: Option[String] = None,
  disabled: Bool = false,
) -> Unit does View

/// A field for several lines of text, as `field`.
fn long_field(
  label: String,
  state: State[String],
  placeholder: String = "",
  hint: String = "",
  problem: Option[String] = None,
  disabled: Bool = false,
) -> Unit does View

/// A box that is ticked while `state` is true. One of a draft says below it why its value is refused.
fn checkbox(label: String, state: State[Bool], disabled: Bool = false) -> Unit does View

/// A list of `all`, in which the value of `state` is chosen. Each value is shown as its `Display`
/// text. A value that is not in `all` is shown as well, until a person chooses another one.
///
/// ```ml
/// import std/encoding (Codec)
/// import std/web/page (View, choice, state)
///
/// type Stage = | Planned | Active deriving (Eq, Codec)
///
/// impl Display for Stage {
///   fn display(self) -> String { if self == Planned { "planned" } else { "active" } }
/// }
///
/// fn stage() -> Unit does View { choice("Stage", state(Planned), [Planned, Active]) }
/// ```
fn choice[T: Eq + Display](
  label: String,
  state: State[T],
  all: Array[T],
  hint: String = "",
  problem: Option[String] = None,
  disabled: Bool = false,
) -> Unit does View

/// A field for files that a person chooses from the machine or drops on it. `run` gets those that
/// were chosen, one at most unless `several` is true. `accept` says which ones are offered, such as
/// `image/*,.pdf`; a person can choose others anyway.
///
/// ```ml
/// import std/web/page (View, file_field, p, state, text)
///
/// fn picture() -> Unit does View {
///   let chosen = state("")
///   file_field("Picture", accept: "image/*", run: fn(files) {
///     if let Some(file) = files.first() { chosen.set("${file.name()}, ${file.size()} bytes") }
///   })
///   p { text(chosen.get()) }
/// }
/// ```
fn file_field(
  label: String,
  accept: String = "",
  several: Bool = false,
  at: String = caller,
  run: Handler[Array[PageFile]],
) -> Unit does View

/// Fields that are sent together: `form(add) { field(..)  submit("Add") }` runs `add` when a person
/// presses the button of `submit`, or Enter in a field for one line. While that code runs, sending
/// the form again does nothing. The form ends with the reason if `add` failed, and with what is wrong
/// with a `Draft` whose fields are in it and belongs to no field.
fn form[X: Display, Y: Display, E](
  run: kept fn() -> Unit does (Action, Fail[X], Fail[Y]),
  class: String = "",
  at: String = caller,
  body: fn() -> Unit does (Form, View, E),
) -> Unit does View, E

/// The button that sends the `form` around it. While the code of the form runs, it is as a `button`
/// whose code runs. With `disabled`, the form cannot be sent, also not with Enter.
fn submit(
  label: String,
  kind: ButtonKind = Main,
  disabled: Bool = false,
) -> Unit does View, Form

/// A part of the page that stands in front of it with the title `label` while `state` is true. Nothing
/// behind it can be used meanwhile, and the focus goes back to where it was. Escape closes it.
///
/// ```ml
/// import std/web/page (View, button, dialog, p, state, text)
///
/// fn delete_part() -> Unit does View {
///   let is_asking = state(false)
///   button("Delete", kind: Danger) { is_asking.set(true) }
///   dialog("Delete this note?", is_asking) {
///     p { text("It cannot be brought back.") }
///     button("Keep it") { is_asking.set(false) }
///   }
/// }
/// ```
fn dialog[E](
  label: String,
  state: State[Bool],
  class: String = "",
  body: fn() -> Unit does (View, E),
) -> Unit does View, E

/// Says something in passing, such as `Saved`, and is read aloud when it changes. It has its place on
/// the page also while `message` is empty, because only a change of what is there is read aloud.
fn notice(message: String) -> Unit does View

/// Says that something went wrong, and is read aloud when it appears.
fn problem(message: String) -> Unit does View
```

### What the page remembers

- `State[T]`, an opaque type. Something that a page remembers from draw to draw. Read it with `get`, in a draw and in the code of an event alike: there it is the value at that moment, also after a wait.

```ml
/// A state with `first` as its value until it is changed:
///
/// ```ml
/// import std/web/page (View, button, p, state, text)
///
/// fn counter() -> Unit does View {
///   let count = state(0)
///   p { text("${count.get()} clicks") }
///   button("Click") { count.update(fn(old) old + 1) }
/// }
/// ```
///
/// It is found again by where the call is written (`at`, which the compiler fills in). So a state
/// inside of an `if` is its own, and one that a draw does not make is gone, and comes back with
/// `first`. The items of a list are drawn with `each`, which gives each item states of its own.
fn state[T: Codec](first: T, at: String = caller) -> State[T] does View

/// A state that is kept in the address, as `?name=value`, so that it is there after a reload and for
/// whoever gets the link: `let show = query("show", All)`. While it has its first value, the address
/// does not name it. A change makes no new entry in the history of the browser; `go` and `link` do.
/// The same name is the same state everywhere on the page.
fn query[T: Codec](name: String, first: T) -> State[T] does View

/// A state that the browser keeps for the next visit, and for the other tabs with a page of the same
/// server: `let me = stored("me", "")`. The same name is the same state everywhere on the page. The
/// first page of a service has its first value. A browser may keep nothing, as when a person forbids
/// it; the state is then as one of `state`. Panics if the page has the name with another first value as well.
fn stored[T: Codec](name: String, first: T) -> State[T] does View

/// Whether the browser has a network connection now, read in a draw and in the code of an event
/// alike. A service that writes the first page assumes `true`.
fn is_online() -> Bool does Reading

/// Whether the tab of the page is visible now, read in a draw and in the code of an event alike.
/// A service that writes the first page assumes `true`.
fn is_visible() -> Bool does Reading

/// Draws `body` for each of `items`, with states of its own for each. `key` says which item it is,
/// such as the id of a note, so that a row keeps its states, its focus, and what people typed when
/// other rows come, go, or move:
///
/// ```ml
/// import std/web/page (View, each, li, text, ul)
///
/// type Note = { id: i32, title: String }
///
/// fn list(notes: Array[Note]) -> Unit does View {
///   ul {
///     each(notes, fn(note) note.id, fn(note) {
///       li { text(note.title) }
///     })
///   }
/// }
/// ```
///
/// Two items with one key are a panic, which ends the page. So a key is an id, and not a text that people
/// write: a list without ids is drawn with `for`.
fn each[I: Iter, K: Display, E](
  items: I,
  key: fn(I.Item) -> K,
  at: String = caller,
  body: fn(I.Item) -> Unit does (View, E),
) -> Unit does View, E

/// Draws `body` with states of its own for each `key`: with another key, everything in it starts
/// fresh, as an editor for another note.
fn keyed[E](
  key: String,
  at: String = caller,
  body: fn() -> Unit does (View, E),
) -> Unit does View, E
```

### What people type into a form, checked and read as a record

- `Draft[T]`, an opaque type. What people typed into the fields of a form for a record `T`. `draft` makes it.

```ml
/// A draft of a `T`, whose fields begin empty. Each field of the record is a state: `text` is what people
/// type into it, and `field` its value.
///
/// ```ml
/// import std/encoding (Codec, Decode, Encode)
/// import std/web/page (Draft, View, draft, field, form, submit)
///
/// pub opaque type Title = String deriving (Display, Encode, Decode(title))
///
/// pub fn title(text: String) -> Title does Fail[String] {
///   if text.trim().is_empty() { Fail.raise("a note needs a title") }
///   Title(text)
/// }
///
/// type NewNote = { title: Title, stars: i32 } deriving (Codec)
///
/// fn note_form() -> Unit does View {
///   let note: Draft[NewNote] = draft()
///   let add = fn() {
///     if let Some(new) = note.read() { print_note(new) }
///   }
///   form(add) {
///     field("Title", note.text(.title))
///     field("Stars", note.text(.stars), kind: Number)
///     submit("Add")
///   }
/// }
///
/// fn print_note(_note: NewNote) -> Unit {}
/// ```
///
/// The functions that check the fields, such as `title`, are those that a service runs when it reads
/// the same type. So the page and the service cannot disagree.
fn draft[T: Codec](at: String = caller) -> Draft[T] does View

/// A draft of a `T` whose fields begin with those of `value` that have the same names, as for the
/// change of a note that is there.
fn draft_from[T: Codec, V: Encode](value: V, at: String = caller) -> Draft[T] does View
```

### Data of a service

- `Data[T, X]`, an opaque type. Data that a part loads. `load` and `live` make it. `X` is the failure of the service's operation.
- `Changes[C]`, an opaque type. A stream of changes that a page listens to. `changes` makes it.

```ml
/// What the page has of the data. `Problem[X]` says whether the service failed with `X` or the call
/// itself had a `CallProblem`.
pub type Load[T, X] =
  /// No answer came yet to the request of this draw. `before` is the answer to the one before it, as
  /// for a search whose text changed.
  | Loading { before: Option[T] }
  | Loaded(T)

  /// The last load failed. `before` is what was there until then.
  | Failed { problem: Problem[X], before: Option[T] }
  deriving (Eq, Debug)
```

```ml
/// The data that `call` asks a service for, loaded when the part appears and whenever the request changes:
///
/// `let stats = load { with notes_api.at(remote.here); Notes.stats()? }`
///
/// **`call` runs more than once.** At each draw it runs up to its request, which does not leave the page: only the request
/// says whether it is another one than before. When the answer is there, `call` runs again, and gets it. It can do nothing
/// but ask, so nothing happens twice. But what takes long belongs before `load`, and not into it. A `call` that asks for
/// nothing, or for a second thing, stops the page: each load asks for one thing.
///
/// What `call` depends on is read before it, as in `let searched = search.get()`. `show` draws the data.
/// `X` is the failure of the service's operation, besides `CallProblem`; pass it on with `??` in the block.
fn load[T: Codec, X: Codec + Display](
  at: String = caller,
  call: kept fn() -> T does (Http, Fail[CallProblem], Fail[X]),
) -> Data[T, X] does View

/// The data that `call` asks for, as `load` gives it, kept current with a stream of changes: `apply`
/// gives the value after a change, or `None` when only a new load can say it. A change that the
/// loaded value has already is not applied twice, and one that comes before the value waits for it.
///
/// ```ml
/// import std/encoding (Codec)
/// import std/net/http (Http)
/// import std/net/remote (CallProblem, Feed, Versioned)
/// import std/web/page (View, changes, li, live, show, text, ul)
///
/// type Change = | Added { name: String } deriving (Codec(tag: "type"))
///
/// effect Guests {
///   fn names() -> Versioned[Array[String]] does Fail[CallProblem]
///   fn changes() -> Feed[Versioned[Change]] does Fail[CallProblem]
/// }
///
/// /// As `asterion api write` makes it for the API of `Guests`.
/// fn at[T, E](address: String, body: fn() -> T does (Guests, E)) -> T does Http, E {
///   let service = remote.service(remote.api("/api/guests", version: "1", reads: ["names"]), address)
///   handle body() {
///     Guests.names() => service.call("names").send()?
///     Guests.changes() => service.call("changes").send_feed()?
///   }
/// }
///
/// fn after(names: Array[String], change: Change) -> Option[Array[String]] {
///   match change { Added { name } => Some(names.push(name)) }
/// }
///
/// fn guests() -> Unit does View {
///   let others = changes {
///     with at(remote.here)
///     Guests.changes()?
///   }
///   let names = live(others, after) {
///     with at(remote.here)
///     Guests.names()?
///   }
///   show(names, fn(names) {
///     ul { for name in names { li { text(name) } } }
///   })
/// }
/// ```
fn live[T: Codec, C: Codec, X: Codec + Display](
  changes: Changes[C],
  apply: kept fn(T, C) -> Option[T],
  at: String = caller,
  call: kept fn() -> Versioned[T] does (Http, Fail[CallProblem], Fail[X]),
) -> Data[T, X] does View

/// Draws `body` with the data, and says in words that it is on its way, that it cannot be had, with a
/// button that tries again, and that its changes are not heard for a moment:
/// `show(notes, fn(notes) { .. })`. What was there before a load failed stays below the words.
///
/// While the answer to another request is on its way, as for a search, only the words are there. With
/// `keeps: true`, the last answer stays until the next one comes.
fn show[T: Decode, X: Decode + Display](
  data: Data[T, X],
  keeps: Bool = false,
  at: String = caller,
  body: fn(T) -> Unit does View,
) -> Unit does View

/// The JSON that another service answers `request` with, as `load` gives it.
fn load_from[T: Codec](request: Request, at: String = caller) -> Data[T, Never] does View

/// The changes that a service tells, from the code that asks for them:
///
/// `changes { with notes_api.at(remote.here); Notes.changes()? }`
///
/// The code runs as that of `load` does: up to its request to know it, and once more to open the stream.
///
/// Each tab keeps a connection for it. Over plain `http`, a browser has six for all tabs of a server together, so with six
/// tabs open nothing gets an answer any more. Over `https`, which is HTTP/2, there is no such end.
fn changes[C](
  call: kept fn() -> Feed[Versioned[C]] does (Http, Fail[CallProblem], Fail[Never]),
) -> Changes[C]
```

### What the code of an event does

- `PageFile`, an opaque type. A file that a person chose with a `file_field`.

```ml
/// Goes to `address`, as a `link` does: what no route of the app has, the browser loads, and an address
/// that is code, such as `javascript:alert(1)`, leads nowhere.
fn go(address: String) -> Unit does Action

/// Puts `content` into the clipboard.
fn copy(content: String) -> Unit does Action

/// Gives the person a file with these bytes, which the browser keeps where it keeps downloads.
fn download(name: String, bytes: Array[u8]) -> Unit does Action

/// Puts the focus on the field or the button `label` once the page shows it: `is_editing.set(true)`
/// and then `focus("Title")`. If several have this label, it is the one nearest to what has the
/// focus now.
fn focus(label: String) -> Unit does Action

/// Runs `run` beside the code of this event, which goes on at once. So a button is not busy while a
/// message waits to go away:
///
/// ```ml
/// import std/async (Async)
/// import std/time (Duration)
/// import std/web/page (View, button, notice, start, state)
///
/// fn save_part() -> Unit does View {
///   let message = state("")
///   button("Save") {
///     message.set("Saved")
///     start {
///       Async.sleep(Duration.seconds(3))
///       message.set("")
///     }
///   }
///   notice(message.get())
/// }
/// ```
fn start(run: Run) -> Unit does Action

/// Runs `run` once when the part of the page appears, and stops it when the part goes:
///
/// ```ml
/// import std/async (Async)
/// import std/time (Clock, Duration, Time)
/// import std/web/page (State, View, on_appear, p, state, text)
///
/// fn clock() -> Unit does View {
///   let now: State[Option[Time]] = state(None)
///   on_appear {
///     while true {
///       now.set(Some(Clock.now()))
///       Async.sleep(Duration.seconds(1))
///     }
///   }
///   if let Some(now) = now.get() { p { text("${now}") } }
/// }
/// ```
///
/// A service that writes the first page does not run it.
fn on_appear(at: String = caller, run: Run) -> Unit does View

/// Runs `run(value)` when the part appears and each time `value` changes, stopping the earlier
/// run first. Useful for debounced saving, reacting to `is_online()` or `is_visible()`, or
/// loading details when a selection changes.
fn on_change[T: Encode](value: T, at: String = caller, run: Handler[T]) -> Unit does View

/// Runs `run` once when a part that was drawn goes away.
fn on_disappear(at: String = caller, run: Run) -> Unit does View

/// Asks the browser to warn a person who tries to close or reload the tab while `when` is true,
/// such as while there are unsaved changes.
fn warn_before_leave(when: Bool) -> Unit does View
```

### The pages of an app

- `PageRoute`, an opaque type. A page and its address.

```ml
/// The page `view` at the addresses of `path`, which is written as on a server: `/notes/:id` has a
/// part with a name, which `param("id")` reads, and `*` at the end stands for all that is left, as in
/// `/files/*path`. If several routes fit, the one that says most counts, whatever their order.
///
/// ```ml
/// import std/web/page (PageRoute, View, h1, param, route, text)
///
/// fn notes_page() -> Unit does View { h1 { text("Notes") } }
///
/// fn note_page() -> Unit does View {
///   let id: i32 = param("id")
///   h1 { text("Note ${id}") }
/// }
///
/// fn app() -> Array[PageRoute] { [route("/", notes_page), route("/notes/:id", note_page)] }
/// ```
///
/// A service has to know these addresses too, or loading one of them again is a 404: `server.pages` of
/// `std/web/page/server` gives it a route for each.
///
/// Each address is a part of its own, so the page of another note starts fresh. The path `*` alone is
/// the page for what is not found; without one, the page says that there is none.
fn route(path: String, view: kept fn() -> Unit does View) -> PageRoute

/// The part `name` of the address. If its text is no `T`, as `/notes/tea` for an `i32`, there is no
/// such page.
fn param[T: Decode](name: String) -> T does View

/// The title of the window, which the history and the bookmarks show, and which is read aloud when
/// the page appears. Without one, it is that of `index.html`.
fn title(text: String) -> Unit does View

/// Ends the page: there is none at this address, as for a note that was deleted. A service answers
/// with status 404.
fn not_found() -> Never does View
```

### What a page and its code can do

- `Detail`, an opaque type. For a handler of `View`: something of an element besides its name and what is in it.
- `Remembered`, an opaque type. For a handler of `View`: what the page has for a state.
- `Slot`, an opaque type. For a handler of `View`: what the page knows of a load.
- `Wish`, an opaque type. For a handler of `View`: something of a page that is no element.

```ml
/// Says what is on a page. Such a function runs again for every draw and changes nothing.
pub effect View = Drawing, Reading

/// What the code of an event can do: read and change states, call a service and wait for it, go to
/// another address, wait for a time, and ask for the time and for random numbers. Nothing else is in
/// it, so that a test can answer all of it.
pub effect Action = Acting, Reading, Http, Async, Clock, Random

/// What a draw and the code of an event can both read.
pub effect Reading {
  /// The value of the state at `place`, or `None` while it has its first value.
  fn cell(place: String) -> Option[Remembered]

  /// The texts that the address or the browser has for the state at `place`.
  fn outside(place: String) -> Array[String]

  /// What was loaded for `place`, or `None` before anything was asked.
  fn slot(place: String) -> Option[Slot]

  /// Whether the page hears the stream with this key.
  fn hears(stream: String) -> Updates

  /// Whether the browser has a network connection now.
  fn is_online() -> Bool

  /// Whether the tab of the page is visible now.
  fn is_visible() -> Bool
}

/// Code that runs when people use the page and gets a value, as the `on_added` of a form.
pub type Handler[T] = kept fn(T) -> Unit does Action

/// Code that runs when people use the page, as the `on_changed` of a row.
pub type Run = kept fn() -> Unit does Action

/// What a link leads to.
pub type LinkTarget =
  /// The page that is shown.
  | Here
  /// Another page of the app.
  | Inside
  /// Something else, which is the matter of the browser.
  | Outside
  deriving (Eq, Debug)

/// Whether the page hears the changes of a stream.
pub type Updates =
  | Listening

  /// The stream ended (`None`) or broke, and the page listens again in a moment.
  | Paused(Option[CallProblem])

  /// The page does not listen any more, as when it is older than the service.
  | Stopped(CallProblem)
  deriving (Eq, Debug)

/// For a handler of `Action`: what only the code of an event can do.
pub effect Acting {
  /// Makes the state at `place` what `next` gives for its value now, where `None` is its first one.
  fn change(place: String, next: kept fn(Option[Remembered]) -> Option[Value]) -> Unit

  /// The same for a state that the address or the browser keeps as texts.
  fn change_outside(place: String, next: kept fn(Array[String]) -> Array[String]) -> Unit

  /// Does the load at `place` again.
  fn load_again(place: String) -> Unit

  /// Says why the code with this key failed, or that it did not.
  fn end_code(key: String, problem: Option[String]) -> Unit

  /// Goes to `address`, as a link does.
  fn visit(address: String) -> Unit

  /// Puts the focus on the field or the button `label`.
  fn move_focus(label: String) -> Unit

  /// Puts the focus on the field of the state at `place`.
  fn move_focus_to(place: String) -> Unit

  /// Puts `content` into the clipboard.
  fn put_in_clipboard(content: String) -> Unit

  /// Gives the person a file with these bytes.
  fn hand_over(name: String, bytes: Array[u8]) -> Unit

  /// The bytes of the file with this number that a person chose, or `None` if it cannot be read.
  fn bytes_of(file: i32) -> Option[Array[u8]]

  /// Runs `run` beside the code that asks for it.
  fn begin(run: Run) -> Unit
}

/// For a handler of `View`: what only a draw can do. The functions of `std/web/page` perform it.
pub effect Drawing {
  /// Starts an element. What comes until the next `close` is inside of it.
  fn open(name: String, class: String, id: String) -> Unit

  /// Ends the element that was opened last.
  fn close() -> Unit

  /// Puts text into the element that is open.
  fn write(content: String) -> Unit

  /// Gives the element that is open an attribute, an event, or something for the runner.
  fn add(detail: Detail) -> Unit

  /// Tells the runner something about the page as a whole, such as a load that it wants.
  fn tell(wish: Wish) -> Unit

  /// The place of the list that is written at `at`, whose items have the keys `keys`.
  fn list(at: String, keys: Array[String]) -> String

  /// Starts the item with `key` of the list at `place`.
  fn enter(place: String, key: String) -> Unit

  /// Ends the part that was entered last.
  fn leave() -> Unit

  /// The place of the state or load that the code at `at` makes in the part that is drawn.
  fn place(at: String) -> String

  /// The key of the code of the button or the form that is written at `at`, whether that code runs
  /// now, and why it failed when it ran last.
  fn code(at: String) -> (String, Bool, Option[String])

  /// A name for an element that another one refers to, which no other element of the draw has.
  fn name_element() -> String

  /// The part `name` of the address, or `None` if the pattern of the route has no such part.
  fn part_of_address(name: String) -> Option[String]

  /// What a link to `address` is for this app.
  fn target(address: String) -> LinkTarget

  /// How many fields of drafts were drawn so far.
  fn count_draft_fields() -> usize

  /// What is wrong with the drafts that had a field after the first `from`, and stands beside none.
  fn unsaid(from: usize) -> Array[String]

  /// Ends the draw: there is no such page.
  fn no_page() -> Never
}

/// Why a load failed: the service's own failure `X`, or the call itself had a `CallProblem`.
pub type Problem[X] =
  | Failed(X)
  | OnTheWay(CallProblem)
  deriving (Eq, Debug)
```

### Functions of `State`

```ml
/// The value now.
fn get[T](state: State[T]) -> T does Reading

/// Makes the value `value`.
fn set[T](state: State[T], value: T) -> Unit does Acting

/// Makes the value what `change` gives for the one at this moment, in one step, so that nothing
/// comes between reading and writing it.
fn update[T](state: State[T], change: kept fn(T) -> T) -> Unit does Acting

/// A part of a state as a state of its own, so that a field can change it:
///
/// ```ml
/// import std/encoding (Codec)
/// import std/web/page (View, checkbox, field, state)
///
/// type Wishes = { drink: String, is_warm: Bool } deriving (Codec)
///
/// fn wishes() -> Unit does View {
///   let all = state(Wishes { drink: "Tea", is_warm: true })
///   field("Drink", all.piece(fn(all) all.drink, fn(all, drink) { ..all, drink }))
///   checkbox("Warm", all.piece(fn(all) all.is_warm, fn(all, is_warm) { ..all, is_warm }))
/// }
/// ```
fn piece[T, P](state: State[T], get: kept fn(T) -> P, set: kept fn(T, P) -> T) -> State[P]
```

### Functions of `Draft`

```ml
/// The value of a field as a state, for a `choice` or a `checkbox`, or to change it from code:
/// `note.field(.color)`. The reason why it is refused stands beside the field that shows it. A record in
/// the record is one value here, so `.address.city` is a panic.
fn field[T: Decode, V: Codec](draft: Draft[T], field: FieldOf[T, V]) -> State[V]

/// What people type for a field, for a `field` or a `long_field`: `note.text(.stars)`. It stays as it is,
/// also if it is no number where one is needed.
fn text[T: Decode, V](draft: Draft[T], field: FieldOf[T, V]) -> State[String]

/// Whether the box for a field is ticked, for the `checkbox` of a type that takes only one of both, such
/// as terms that have to be accepted: `order.ticked(.terms)`.
fn ticked[T: Decode, V](draft: Draft[T], field: FieldOf[T, V]) -> State[Bool]

/// The record that the draft holds. `None` if a field is wrong: then the reasons stand beside the
/// fields, and the focus is on the first of them.
fn read[T: Decode](draft: Draft[T]) -> Option[T] does Action

/// Reads the draft and gives the record to `call`, unless a field is wrong. `None` if nothing came of
/// it: then the page says why, beside the field that the service refused or below the form.
///
/// ```ml
/// import std/encoding (Codec)
/// import std/net/http (Http)
/// import std/net/remote (CallProblem)
/// import std/web/page (Draft, Run, View, draft, field, form, submit)
///
/// type Name = { name: String } deriving (Codec, Debug, Eq)
///
/// effect Guests { fn sign(name: Name) -> Result[i32, String] does Fail[CallProblem] }
///
/// /// As `asterion api write` makes it for the API of `Guests`.
/// fn at[T, E](address: String, body: fn() -> T does (Guests, E)) -> T does Http, E {
///   let service = remote.service(remote.api("/api/guests", version: "1"), address)
///   handle body() {
///     Guests.sign(name) => service.call("sign").argument("name", name).send_result()?
///   }
/// }
///
/// fn sign_form(on_signed: Run) -> Unit does View {
///   let guest: Draft[Name] = draft()
///   let sign = fn() {
///     with at(remote.here)
///     if let Some(_) = guest.send(fn(name) Guests.sign(name)??) {
///       guest.clear()
///       on_signed()
///     }
///   }
///   form(sign) {
///     field("Name", guest.text(.name))
///     submit("Sign")
///   }
/// }
/// ```
fn send[T: Decode, R, X: Display, E](
  draft: Draft[T],
  call: fn(T) -> R does (Fail[CallProblem], Fail[X], E),
) -> Option[R] does Action, E

/// Shows why a call with the record did not work: beside each field that the service refused, and the rest
/// below the form.
fn refuse[T](draft: Draft[T], problem: CallProblem) -> Unit does Action

/// Makes the fields what they were at first, and takes all reasons away.
fn clear[T](draft: Draft[T]) -> Unit does Action

/// Shows what is wrong with the draft and belongs to no field on the page. A `form` does that at its
/// end by itself, unless this says it somewhere else.
fn problem[T](draft: Draft[T]) -> Unit does View
```

### Functions of `Data`

```ml
/// What the page has of the data now, for a page that says it in words of its own. Most use `show`.
fn get[T: Decode, X: Decode](data: Data[T, X]) -> Load[T, X] does Reading

/// Loads the data again, from the code of an event. What is there stays until the answer comes.
fn reload[T, X](data: Data[T, X]) -> Unit does Acting

/// Whether the page hears the changes of the data now.
fn updates[T, X](data: Data[T, X]) -> Updates does Reading
```

### Functions of `PageFile`

```ml
/// Its name, without folders.
fn name(file: PageFile) -> String

/// Its type as the browser guesses it from the name, such as `image/png`, or an empty text.
fn media_type(file: PageFile) -> String

/// How many bytes it has.
fn size(file: PageFile) -> u64

/// Its bytes, or `None` if it cannot be read any more, as when it was deleted meanwhile. All of it is
/// in memory then, so look at `size` first.
fn bytes(file: PageFile) -> Option[Array[u8]] does Action
```

## `std/web/page/browser`
Runs the pages of an app in the browser that they are in.

```ml
import std/web/page (PageRoute, View, h1, route, text)
import std/web/page/browser

fn hello() -> Unit does View { h1 { text("Hello") } }

fn app() -> Array[PageRoute] { [route("/", hello)] }

fn main() { browser.run(app()) }
```

A test uses the same app with `std/web/page/visit`.

Works only in the browser.

- `Happening`, an opaque type. Something that happened on the page.
- `Screen`, an opaque type. What the window shows.

```ml
/// The window of a browser with a page in it. Only a page has it, and only `browser.run` uses it.
/// Its operations are for a handler, and can change.
pub effect Browser {
  /// The path and the query of the address, and the name of the entry of the history.
  fn address() -> (String, String)

  /// The texts that the browser keeps for this server, by name.
  fn stored() -> Array[(String, String)]

  /// Whether the browser has a network connection now.
  fn is_online() -> Bool

  /// Whether the tab of the page is visible now.
  fn is_visible() -> Bool

  /// Makes the element with the id `app` show a page. The first time, it takes over what a service
  /// wrote.
  fn show(screen: Screen) -> Unit

  /// What happened on the page since the last call, oldest first. Waits until something has.
  fn next() -> Array[Happening]

  /// Puts something after what `next` gives.
  fn post(happening: Happening) -> Unit

  /// The same once everything that is ready to run has run.
  fn post_soon(happening: Happening) -> Unit

  /// The answer that a service wrote into the page for `request`, which is used up then.
  fn answer(request: Request) -> Option[Response]

  /// The bytes of the file with this number that a person chose, or `None` if it cannot be read.
  fn bytes_of(file: i32) -> Option[Array[u8]]
}
```

```ml
/// Shows the page of `app` at the address of the window, and goes on until people leave it. What a
/// service wrote with `server.pages` is taken over: its elements stay, and its data is not loaded
/// again.
fn run(app: Array[PageRoute]) -> Unit does Browser, Http, Clock, Random, Async
```

## `std/web/page/server`
The pages of an app as routes of a service, which writes the first page of each address: people see
it before its script runs, and search engines and previews read it.

```ml
import std/net/http (HttpStream, Route)
import std/system/files (Files)
import std/web/page (PageRoute, View, h1, text)
import std/web/page/server

fn hello() -> Unit does View { h1 { text("Hello") } }

fn app() -> Array[PageRoute] { [page.route("/", hello)] }

fn routes() -> Array[Route[(Files, HttpStream)]] {
  server.pages(app(), "page", fn(_) http.empty(status: 404))
}
```

Works only in native programs.

```ml
/// A route for each page of `app`, and one for the files in `folder`, such as the script and the
/// styles. A page is the file `index.html` of the folder with the first page in its element with the
/// id `app`, which is empty in the file.
///
/// `answer` answers the calls that the page needs to begin, in this process: for an API, it is
/// `fn(request) { with notes; notes_api.answer(request) }`. Each has the cookies of whoever asked for the page, so it
/// shows what that person may see. A call that gets status 404 is left for the script. If it fails, this page does, as a
/// route that fails.
///
/// The status is 404 for an address that a page says `not_found` for, and for one that no page has,
/// if the app has a page `*` for those. Panics for an empty `folder`: `.` is the current one.
fn pages[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
  app: Array[PageRoute],
  folder: String,
  answer: kept fn(Request) -> Response does (Files, HttpStream, Fail[X], Fail[Y], Fail[Z], E),
) -> Array[Route[(Files, HttpStream, E)]]

/// Answers with the page of `app` at the address of `request`, or with the file of `folder` there, such as the script and the
/// styles: what `pages` does, for a service that is a function. It is its last arm, and answers other methods than `Get`
/// and `Head` with 405.
///
/// `answer` answers the calls that the page needs to begin, in this process, and what it can fail with is a failure of the
/// page. The rest is as for `pages`.
///
/// ```ml
/// import std/net/http (HttpStream, Refusal, Request, Response)
/// import std/system/files (FileError, Files)
/// import std/web/page (PageRoute, View, h1, text)
/// import std/web/page/server
///
/// fn hello() -> Unit does View { h1 { text("Hello") } }
///
/// fn app() -> Array[PageRoute] { [page.route("/", hello)] }
///
/// fn answer(
///   request: Request,
/// ) -> Response does Files, HttpStream, Fail[Refusal], Fail[FileError] {
///   server.page(app(), "page", request, fn(_) http.empty(status: 404))?
/// }
/// ```
///
/// Also known as `ssr`, `render`.
fn page[E](
  app: Array[PageRoute],
  folder: String,
  request: Request,
  answer: fn(Request) -> Response does (Files, HttpStream, E),
) -> Response does Files, HttpStream, Fail[Refusal], Fail[FileError], E
```

## `std/web/page/visit`
A page in a test, used as a person uses it: open an address, type into a field, press a button,
follow a link, and read what the page shows.

```ml
import std/web/page (PageRoute, View, button, p, route, state, text)
import std/web/page/visit

fn counter() -> Unit does View {
  let count = state(0)
  p { text("${count.get()} clicks") }
  button("Click") { count.update(fn(old) old + 1) }
}

fn app() -> Array[PageRoute] { [route("/", counter)] }

visit.without_calls {
  assert(visit.open(app()).click("Click").click("Click").shows("2 clicks"))
}
```

Every step gives the page after it, when the code of the event and all loads after it have run to
their end. A call is sent with `Http`, so a test answers it with a pretend service, as with
`http.answered`. Waiting takes no time, the clock starts at noon on the first of January 2026, and
random numbers are the same in every run.

- `Visit`, an opaque type. A page in a test.

```ml
/// Runs `body` for a page that calls no service: a request is a panic that names it.
fn without_calls[T, E](body: fn() -> T does (Http, E)) -> T does E

/// The page of `app` at `address`, such as `/notes/3?show=text`, with everything that it loads.
/// `stored` has the names and the JSON of what the browser kept since an earlier visit.
fn open(
  app: Array[PageRoute],
  address: String = "/",
  stored: Array[(String, String)] = [],
) -> Visit does Http

/// The page after a click on the button, the link, or the box to tick that is called `label`. If
/// several rows of a list have one, `in_row` is the key of the row.
fn click(page: Visit, label: String, in_row: String = "") -> Visit does Http

/// The page after `text` was typed into the field `label`, in place of what was in it. A field is
/// found by the text of its label, or else by its `aria-label`, `placeholder`, or `name`.
fn type_into(page: Visit, label: String, text: String, in_row: String = "") -> Visit does Http

/// The page after a person chose `option` in the choice `label`.
fn choose(page: Visit, label: String, option: String, in_row: String = "") -> Visit does Http

/// The page after a person chose the files with these names and bytes in the field `label`. Each has the media
/// type that a browser guesses from its name.
fn choose_files(
  page: Visit,
  label: String,
  files: Array[(String, Array[u8])],
  in_row: String = "",
) -> Visit does Http

/// The page after a press on the key `key`, named as for `on_key`, where the focus is:
/// `page.type_into("Title", "Tea").press("Enter")`. The code of `on_key` hears it, Escape closes a
/// dialog, Enter sends the form of a field and presses a button, the space ` ` presses a button and ticks a box,
/// and Tab goes to the next field, button, or link, and Shift+Tab to the one before. A key that nothing hears is
/// a mistake of the test.
fn press(page: Visit, key: String) -> Visit does Http

/// The page after the button of the browser that goes back.
fn back(page: Visit) -> Visit does Http

/// The page after the button of the browser that goes forward again.
fn forward(page: Visit) -> Visit does Http

/// The page after `time` went by, with what `start` and `on_appear` began, and broken streams heard again.
fn wait(page: Visit, time: Duration) -> Visit does Http

/// The page after it heard `change` on `changes`: the next one after what it shows, or with `skipped` others before it that
/// did not come. A visit opens no stream itself: a test can go on from one page in two ways, and a stream cannot.
fn hears[C: Encode](
  page: Visit,
  changes: Changes[C],
  change: C,
  skipped: u64 = 0,
) -> Visit does Http

/// The page after the stream `changes` ended, or broke because of `problem`. After a `wait` it is heard again.
fn hears_end[C: Encode](
  page: Visit,
  changes: Changes[C],
  problem: Option[CallProblem] = None,
) -> Visit does Http

/// Presses the button `label` and runs its code until it waits for a call, so that a test sees the
/// page between a press and the answer, and the request of the call. `answers` answers the calls
/// before that one. The request is `None` if the code ended. The page does no loads yet, so a test
/// sees that it waits for them as well.
fn click_until_call(
  page: Visit,
  label: String,
  answers: Array[Result[Response, HttpError]] = [],
) -> (Visit, Option[Request])

/// Whether the page shows `text` somewhere.
fn shows(page: Visit, text: String) -> Bool

/// The text of the page, without the elements. Each part that has a line of its own, such as a heading, an
/// item of a list, a cell, or a button, is one here as well.
fn text(page: Visit) -> String

/// The page as HTML, as a service would write it.
fn html(page: Visit) -> String

/// The path and the query of the address, or the address for which the browser left the app.
fn address(page: Visit) -> String

/// The page after the browser went offline (`false`) or came back online (`true`).
fn set_online(page: Visit, is_online: Bool) -> Visit does Http

/// The page after the tab was hidden (`false`) or shown again (`true`).
fn set_visible(page: Visit, is_visible: Bool) -> Visit does Http

/// Whether the page asks the browser to warn before closing or reloading the tab.
fn is_warning_before_leave(page: Visit) -> Bool

/// Sends a named event with `detail` to the element whose `id` or tag name is `target`.
fn send_event(
  page: Visit,
  target: String,
  name: String,
  detail: String = "",
) -> Visit does Http

/// The title that the page gave the window, or an empty text.
fn title(page: Visit) -> String

/// Whether the page says that there is no page at this address, which a service answers with status 404.
fn is_missing(page: Visit) -> Bool

/// The label of the field, the button, or the link that has the focus.
fn focused(page: Visit) -> Option[String]

/// The JSON that the browser keeps as `name`, or `None` while the state has its first value.
fn stored(page: Visit, name: String) -> Option[String]

/// What the page put into the clipboard last.
fn copied(page: Visit) -> Option[String]

/// The names and the bytes of the files that the page gave the person.
fn downloads(page: Visit) -> Array[(String, Array[u8])]
```
