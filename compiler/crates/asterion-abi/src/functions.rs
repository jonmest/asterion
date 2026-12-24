//! The functions of the runtime library that compiled code calls.
//!
//! All parameters and results are words. A function borrows an argument unless its description says
//! that it takes it: then the caller gives up its reference. A result that is an object is new: the
//! caller owns it.
//!
//! To add a function, add one line to the list in [`with_runtime_functions`], or to the one in
//! `effect_functions.rs` if it is an operation of an effect of the system. Then write the function
//! with the same name and the same number of parameters in `exports.rs` of the runtime library. The
//! runtime library does not compile until both agree.

/// Calls the macro `$then` with the list of all functions of the runtime library, in the order of
/// their table. Each line is `fn name(parameters) -> result = Variant;`, where the result is
/// `Nothing`, `Word`, `Pair` (a value and a stop signal), or `Panic`.
#[macro_export]
macro_rules! with_runtime_functions {
    ($then:ident) => {
        // Those of the effects of the system come after these.
        $crate::with_effect_functions! { $then
            /// Reserves memory for an object of `bytes` bytes, and counts it as alive. The caller
            /// fills in all of its words.
            fn ast_alloc(bytes) -> Word = Alloc;
            /// Lets go of a reference to an object whose count is not above one: frees it if this
            /// was the last reference, and then lets go of its fields. Takes the object.
            fn ast_release(object) -> Nothing = Release;
            /// Adds a reference to any object, as the inline code does: a plain count goes up by
            /// one, a shared count down by one, a static object stays. Compiled code calls it on
            /// the paths that are rarely taken, instead of making the code longer.
            fn ast_retain(object) -> Nothing = Retain;
            /// Lets go of one reference to any object, as the inline code does: a count above one
            /// goes down by one, anything else not static goes through `ast_release`. Takes the
            /// object. Compiled code calls it on the paths that are rarely taken.
            fn ast_drop(object) -> Nothing = Drop;
            /// Adds a reference to an object that is shared between tasks.
            fn ast_retain_shared(object) -> Nothing = RetainShared;
            /// Marks an object and everything that it holds as shared between tasks, after it
            /// was stored into an object that is shared already.
            fn ast_share(object) -> Nothing = Share;
            /// Puts the object `value` into the cell, an object with one field, and gives back the
            /// one that was there, in one step for all tasks (PRG-121).
            fn ast_cell_swap(cell, value) -> Word = CellSwap;
            /// The object that is in the cell now, while other tasks change it.
            fn ast_cell_read(cell) -> Word = CellRead;
            /// Puts the object `after` into the cell if `before` is still there, in one step for all
            /// tasks, and gives back whether it was.
            fn ast_cell_replace(cell, before, after) -> Word = CellReplace;
            /// Makes an object and everything that it holds static: they are never freed, and no
            /// longer count as alive. Used for the values outside of functions (PRG-04).
            fn ast_make_static(object) -> Nothing = MakeStatic;
            /// The handler for the effect with the key, among the handlers that a function got.
            fn ast_handler(handlers, key) -> Word = Handler;
            /// The handlers of a row variable of a function, which are under its key among the
            /// handlers, or else the handlers themselves (EFF-30).
            fn ast_row_handlers(handlers, key) -> Word = RowHandlers;
            /// The handlers under the key in the object of handlers itself, not in its parents, or
            /// else the handlers themselves (EFF-30).
            fn ast_callee_handlers(handlers, key) -> Word = CalleeHandlers;
            /// A new fiber, for the code of a `handle` whose clauses go on after `resume` (EFF-12).
            fn ast_fiber_new() -> Word = FiberNew;
            /// Runs the closure `body` with `handlers` on the stack of the fiber, and gives back the
            /// result of its `handle`. `objects` is 1 if its results are objects.
            fn ast_fiber_start(fiber, body, handlers, objects) -> Pair = FiberStart;
            /// `resume(value)`: goes on with the code of the fiber, and gives back the result of
            /// its `handle`. `objects` is 1 if the value is an object.
            fn ast_fiber_resume(fiber, value, objects) -> Pair = FiberResume;
            /// An operation of the `handle` of the fiber: puts the code aside and has the closure
            /// `request`, which takes no arguments, called on the stack of the `handle`.
            fn ast_fiber_suspend(fiber, request) -> Pair = FiberSuspend;
            /// Frees a fiber after its `handle` ended.
            fn ast_fiber_free(fiber) -> Nothing = FiberFree;
            /// `Async.sleep(duration)` of a handler of the runtime library (EFF-41). `closure` is
            /// the closure of the clause, which says whose scheduler it is.
            fn ast_async_sleep(closure, micros) -> Pair = AsyncSleep;
            /// `async.scope(body)` with the handlers of the call and the key of `Async`. `objects`
            /// is 1 if the result is an object (EFF-21).
            fn ast_async_scope(body, handlers, key, objects) -> Pair = AsyncScope;
            /// `scope.spawn(task)`: a new task. `objects` is 1 if its result is an object.
            fn ast_async_spawn(scope, task, objects) -> Pair = AsyncSpawn;
            /// `task.wait()`.
            fn ast_async_wait(task) -> Pair = AsyncWait;
            /// `task.cancel()` (EFF-36).
            fn ast_async_cancel(task) -> Nothing = AsyncCancel;
            /// `Async.check()` with the handlers of the call and the key of `Async` (EFF-36).
            fn ast_async_check(handlers, key) -> Pair = AsyncCheck;
            /// `async.timeout(limit, body)`, which gives back an `Option` (EFF-46).
            fn ast_async_timeout(micros, body, handlers, key, objects) -> Pair = AsyncTimeout;
            /// `async.simulate(body)` (EFF-24). `system` is the handler of `Async` of the system,
            /// whose clause it uses with a scheduler of its own.
            fn ast_async_simulate(body, handlers, key, system) -> Pair = AsyncSimulate;
            /// Runs a closure with handlers of the system besides those of the call, for a test. `added` has
            /// the key and the handler of each (PRG-224).
            fn ast_with_system(body, handlers, added) -> Pair = WithSystem;
            /// A number by chance from 0 to a million, for `Async.sleep_about`.
            fn ast_async_chance(handlers, key) -> Word = AsyncChance;
            /// `Lock.new(at_once)` (EFF-47).
            fn ast_async_lock(places) -> Word = AsyncLock;
            /// `lock.run(body)` with the handlers of the call and the key of `Async`.
            fn ast_async_locked(lock, body, handlers, key) -> Pair = AsyncLocked;
            /// `lock.run_now(body)`, which gives back an `Option`.
            fn ast_async_locked_now(lock, body, handlers, key, objects) -> Pair = AsyncLockedNow;
            /// `scope.channel(capacity)` (EFF-23).
            fn ast_async_channel(scope, capacity) -> Pair = AsyncChannel;
            /// A channel for the answer to what goes into `inbox` (EFF-56).
            fn ast_async_answer(inbox) -> Word = AsyncAnswer;
            /// `async_send(channel, value)`, which gives back whether the value went in. `objects`
            /// is 1 if the value is an object.
            fn ast_async_send(channel, value, objects) -> Pair = AsyncSend;
            /// `channel.receive()`, which gives back an `Option`.
            fn ast_async_receive(channel) -> Pair = AsyncReceive;
            /// `channel.close()`.
            fn ast_async_close(channel) -> Nothing = AsyncClose;
            /// `channel.send_now(value)`.
            fn ast_async_try_send(channel, value, objects) -> Word = AsyncTrySend;
            /// `scope.publisher()` (EFF-48).
            fn ast_async_publisher(scope) -> Word = AsyncPublisher;
            /// `publisher.subscribe(capacity)`.
            fn ast_async_subscribe(publisher, capacity) -> Pair = AsyncSubscribe;
            /// `publisher.publish(value)`.
            fn ast_async_publish(publisher, value, objects) -> Nothing = AsyncPublish;
            /// `publisher.subscribers()`.
            fn ast_async_subscribers(publisher) -> Word = AsyncSubscribers;
            /// The microseconds that the simulation around the code has run (EFF-24).
            fn ast_async_elapsed() -> Word = AsyncElapsed;
            /// Deferred code with effects starts: its task is not cancelled until it ends (EFF-36).
            fn ast_defer_enter() -> Nothing = DeferEnter;
            /// Deferred code with effects ended, in a block that the stop with `value` and `signal`
            /// leaves, or none if `signal` is 0. Gives back the stop signal of the task if it was
            /// cancelled while the code ran, and then lets go of `value` if it is an object.
            fn ast_defer_leave(value, signal) -> Pair = DeferLeave;
            /// Another stop goes on in place of the one with `value` and `signal`, whose `value` is
            /// let go of if it is an object.
            fn ast_stop_replaced(value, signal) -> Nothing = StopReplaced;
            /// Runs the closure `body` with `handlers` and gives back `Some(message)` if a panic
            /// ended it, or `None` if it came to its end, or its stop signal. `objects` is 1 if
            /// the result of the closure is an object (MOD-30).
            fn ast_catch_panic(body, handlers, objects) -> Pair = CatchPanic;
            /// A new turn, for a `handle` whose clauses tasks may run at the same time (EFF-33).
            fn ast_turn_new() -> Word = TurnNew;
            /// A clause takes the turn of its `handle`, and waits for it if another clause has it.
            fn ast_turn_take(turn) -> Nothing = TurnTake;
            /// A clause gives the turn of its `handle` back, if it has it.
            fn ast_turn_give(turn) -> Nothing = TurnGive;
            /// Notes that the program came to the point with this number (CMD-03). Only a program
            /// that is compiled for its coverage calls it.
            fn ast_reached(point) -> Nothing = Reached;
            /// Writes text to standard output. Like the next three, it gives back the stop signal if
            /// the program was asked to stop, also because the text is lost (PRG-11).
            fn ast_print(text) -> Pair = Print;
            /// Writes an array of `u8` to standard output.
            fn ast_print_bytes(bytes) -> Pair = PrintBytes;
            /// Writes text and a line break to the standard error, in one piece (PRG-33).
            fn ast_print_error_line(text) -> Pair = PrintErrorLine;
            /// Writes text to the standard error at once (PRG-33).
            fn ast_print_error(text) -> Pair = PrintError;
            /// `Some` of a `Terminal` if the `ConsolePart` leads to one (PRG-11).
            fn ast_terminal(part) -> Word = Terminal;
            /// `Inspect.tasks()`: what every task does now, as text (PRG-55).
            fn ast_inspect_tasks() -> Word = InspectTasks;
            /// Text for a debugger, with a line for each task that has not ended (PRG-76).
            fn ast_debugger_tasks() -> Word = DebuggerTasks;
            /// `Inspect.cpu_profile(time)`: the profile, or why there is none, as a `Result` (PRG-56).
            fn ast_inspect_processor(millis) -> Pair = InspectProcessor;
            /// `Inspect.memory_profile()`: the profile of the objects that live, as bytes (PRG-57).
            fn ast_inspect_memory() -> Word = InspectMemory;
            /// `Inspect.usage()`: a new `Usage` (PRG-57).
            fn ast_inspect_numbers() -> Word = InspectNumbers;
            /// A panic with a message (EXP-34).
            fn ast_panic(message) -> Panic = Panic;
            /// The text of a failure that no handler of a test catches, with the calls that led to it,
            /// as new text (MOD-23).
            fn ast_failed_in_test(text) -> Word = FailedInTest;
            /// A panic because a result does not fit its type (TYP-43). `number` is the code of the
            /// type, and `place` is text or zero.
            fn ast_overflow(number, place) -> Panic = Overflow;
            /// A panic because of a division by zero (TYP-44). `place` is text or zero.
            fn ast_division_by_zero(place) -> Panic = DivisionByZero;
            /// A panic because an array has no element there (EXP-42). `place` is text or zero.
            fn ast_no_element(position, length, place) -> Panic = NoElement;
            /// Two texts after each other, as new text.
            fn ast_text_join(left, right) -> Word = TextJoin;
            /// `ast_text_join`, but in place if nothing else refers to the first text (TYP-92). It may give
            /// back the same object, with one more reference.
            fn ast_text_append_owned(text, more) -> Word = TextAppendOwned;
            /// Three texts after each other, as new text: a template of more parts needs fewer
            /// steps between, which each copy what came before.
            fn ast_text_join_three(first, second, third) -> Word = TextJoinThree;
            /// The text of a whole number of the type `number` (TYP-50).
            fn ast_integer_text(value, number) -> Word = IntegerText;
            /// The text of a floating-point number of the type `number`, given by its bits (TYP-50).
            fn ast_float_text(bits, number) -> Word = FloatText;
            /// The text of a Unicode scalar value.
            fn ast_char_text(code) -> Word = CharText;
            /// One if two texts are the same, otherwise zero (TYP-49).
            fn ast_text_equal(left, right) -> Word = TextEqual;
            /// Minus one, zero, or one: the left text is less, the same, or greater (TYP-49).
            fn ast_text_compare(left, right) -> Word = TextCompare;
            /// A new array that the caller fills in. `objects` is one if the elements are objects.
            fn ast_array_new(length, objects) -> Word = ArrayNew;
            /// The remainder of two floating-point numbers of the type `number`, given by their
            /// bits, with the sign of the left one (TYP-47).
            fn ast_float_remainder(left, right, number) -> Word = FloatRemainder;
            /// One if a part appears in the text, otherwise zero. An empty part does.
            fn ast_text_contains(text, part) -> Word = TextContains;
            /// One if the text begins with a part, otherwise zero.
            fn ast_text_starts_with(text, part) -> Word = TextStartsWith;
            /// One if the text ends with a part, otherwise zero.
            fn ast_text_ends_with(text, part) -> Word = TextEndsWith;
            /// The text with every part, which is not empty, changed to another text, from the
            /// left, as new text.
            fn ast_text_replace(text, part, by) -> Word = TextReplace;
            /// Text as it is written in code: in quotes, and with escapes (TYP-50).
            fn ast_quote(text) -> Word = Quote;
            /// A character as it is written in code, in single quotes (TYP-50).
            fn ast_quote_character(code) -> Word = QuoteCharacter;
            /// The pieces of the text between the separators, from the left, as an array.
            fn ast_text_split(text, separator) -> Word = TextSplit;
            /// The two pieces around the first separator, or only the text if there is none.
            fn ast_text_split_first(text, separator) -> Word = TextSplitFirst;
            /// The same around the last separator.
            fn ast_text_split_last(text, separator) -> Word = TextSplitLast;
            /// The lines of the text, each ending with a line end.
            fn ast_text_lines(text) -> Word = TextLines;
            /// The pieces of the text between spaces, tabs, and line ends, without empty ones.
            fn ast_text_words(text) -> Word = TextWords;
            /// The text without spaces, tabs, and line ends at the start.
            fn ast_text_trim_start(text) -> Word = TextTrimStart;
            /// The text without spaces, tabs, and line ends at the end.
            fn ast_text_trim_end(text) -> Word = TextTrimEnd;
            /// The texts of an array with a separator between them, or a panic if that is too long.
            fn ast_text_join_parts(separator, parts) -> Pair = TextJoinParts;
            /// The text repeated a number of times, or a panic if that is too long.
            fn ast_text_repeat(text, count) -> Pair = TextRepeat;
            /// The text with the escapes of a string of JSON, or the text itself if it needs none.
            fn ast_text_json_escaped(text) -> Word = TextJsonEscaped;
            /// A value of `Value` of `std/encoding` as text without spaces, written into one buffer.
            fn ast_json_text(json) -> Word = JsonText;
            /// The byte of the text at a position, or the largest `u32` from the end on.
            fn ast_text_unit(text, at) -> Word = TextUnit;
            /// The text between two positions in bytes.
            fn ast_text_part(text, from, to) -> Word = TextPart;
            /// The first position from `at` on with one of the marks or a byte below the space.
            fn ast_text_until(text, at, marks) -> Word = TextUntil;
            /// One if another text stands at a position, otherwise zero.
            fn ast_text_stands_at(text, at, other) -> Word = TextStandsAt;
            /// The text in capital letters, by Unicode rules.
            fn ast_text_to_upper(text) -> Word = TextToUpper;
            /// The text in small letters, by Unicode rules.
            fn ast_text_to_lower(text) -> Word = TextToLower;
            /// The number of characters in the text.
            fn ast_text_char_count(text) -> Word = TextCharCount;
            /// The first characters of the text, or the whole text if it has fewer.
            fn ast_text_take(text, count) -> Word = TextTake;
            /// The text without its first characters.
            fn ast_text_skip(text, count) -> Word = TextSkip;
            /// The text with a character added at the start until it has a number of characters.
            fn ast_text_pad_start(text, count, fill) -> Pair = TextPadStart;
            /// The text with a character added at the end until it has a number of characters.
            fn ast_text_pad_end(text, count, fill) -> Pair = TextPadEnd;
            /// The text without its first units, as many as another text has.
            fn ast_text_without_start(text, start) -> Word = TextWithoutStart;
            /// The text without its last units, as many as another text has.
            fn ast_text_without_end(text, end) -> Word = TextWithoutEnd;
            /// The characters of the text, as an array of their numbers.
            fn ast_text_chars(text) -> Word = TextChars;
            /// A text with the characters whose numbers the array holds, in order.
            fn ast_text_from_chars(characters) -> Word = TextFromChars;
            /// The bytes of the text in UTF-8, as an array.
            fn ast_text_bytes(text) -> Word = TextBytes;
            /// The text that the bytes are in UTF-8, if they are one.
            fn ast_text_from_bytes(bytes) -> Word = TextFromBytes;
            /// The Unicode scalar value of a character.
            fn ast_char_code(code) -> Word = CharCode;
            /// The character with a Unicode scalar value, if there is one.
            fn ast_char_from_code(code) -> Word = CharFromCode;
            /// Whether a character is a letter in Unicode.
            fn ast_char_is_letter(code) -> Word = CharIsLetter;
            /// Whether text is an optional `-` and at least one of the digits `0` to `9`.
            fn ast_is_whole_number(text) -> Word = IsWholeNumber;
            /// Whether text is a number with an optional fraction and exponent, as TYP-53 says.
            fn ast_is_decimal_number(text) -> Word = IsDecimalNumber;
            /// An array with the elements of a list, whose links are the variant at position
            /// `link`. `objects` is one if the elements are objects.
            fn ast_array_from_list(list, link, objects) -> Word = ArrayFromList;
            /// A copy of an array with an element added at the end.
            fn ast_array_push(array, item, objects) -> Word = ArrayPush;
            /// The same, but if nothing else refers to the array, the array itself changes, or moves
            /// its elements to a larger one and keeps none. The caller then only lets go of it.
            fn ast_array_push_owned(array, item, objects) -> Word = ArrayPushOwned;
            /// The elements of one array, and then those of another, as a new array.
            fn ast_array_concat(array, others, objects) -> Word = ArrayConcat;
            /// The same, in place, as `ast_array_push_owned`.
            fn ast_array_concat_owned(array, others, objects) -> Word = ArrayConcatOwned;
            /// A copy of an array with another element at a position, which the caller checked.
            fn ast_array_with(array, position, item) -> Word = ArrayWith;
            /// The same, in place, as `ast_array_push_owned`.
            fn ast_array_with_owned(array, position, item) -> Word = ArrayWithOwned;
            /// A copy of an array with its elements in the opposite order.
            fn ast_array_reverse(array) -> Word = ArrayReverse;
            /// The elements from `from` up to, but not including, `to`, as a new array.
            fn ast_array_slice(array, from, to) -> Word = ArraySlice;
            /// The first `count` elements, or all if there are fewer, as a new array.
            fn ast_array_take(array, count) -> Word = ArrayTake;
            /// The same, in place, as `ast_array_push_owned`.
            fn ast_array_take_owned(array, count) -> Word = ArrayTakeOwned;
            /// A copy of an array with an element before the one at a position, which is at most the length
            /// (TYP-90). `objects` is 1 if elements are objects.
            fn ast_array_insert(array, position, item, objects) -> Word = ArrayInsert;
            /// The same in place if nothing else refers to the array.
            fn ast_array_insert_owned(array, position, item, objects) -> Word = ArrayInsertOwned;
            /// A copy of an array without the element at a position, which it has.
            fn ast_array_remove(array, position) -> Word = ArrayRemove;
            /// The same in place if nothing else refers to the array.
            fn ast_array_remove_owned(array, position) -> Word = ArrayRemoveOwned;
            /// The positions of the elements in the order of a closure, or the other way round if
            /// `descending` is 1. `compare` and `how` are as for `ast_array_sort_by`.
            fn ast_array_places(array, compare, descending, how) -> Pair = ArrayPlaces;
            /// The place of a key in a map, or the one where it would be (TYP-91, decision 0079).
            /// `compare` and `how` are as for `ast_array_sort_by`.
            fn ast_map_find(map, key, compare, how) -> Pair = MapFind;
            /// The value at a place where a key is. `objects` is 1 if values are objects.
            fn ast_map_value(map, place, objects) -> Word = MapValue;
            /// The map with a value at the place that `ast_map_find` gave for the key. Bit 0 of `kinds` says
            /// whether keys are objects, and bit 1 whether values are.
            fn ast_map_put(map, place, key, value, kinds) -> Word = MapPut;
            /// The same in place if nothing else refers to the map. It cannot fail.
            fn ast_map_put_owned(map, place, key, value, kinds) -> Word = MapPutOwned;
            /// The map without what is at a place, or the same map if nothing is there.
            fn ast_map_without(map, place) -> Word = MapWithout;
            /// The same in place if nothing else refers to the map. It cannot fail.
            fn ast_map_without_owned(map, place) -> Word = MapWithoutOwned;
            /// The leaf that a place is in.
            fn ast_map_leaf(map, place) -> Word = MapLeaf;
            /// The place of the first entry in the leaf after the one that a place is in, or 0.
            fn ast_map_next_leaf(map, place) -> Word = MapNextLeaf;
            /// Takes an array out of its place in `object`, right before it changes (`places.rs`).
            fn ast_empty_place(object, path, position) -> Nothing = EmptyPlace;
            /// A copy of an array, ordered by `compare`, which gives an `Ordering`. Equal elements keep
            /// their order. Bits 0 to 15 of `how` are the position of the variant `Greater`. If the bits
            /// above are 0, `compare` is a closure, and otherwise the evidence for `Ord` that has the
            /// closure at this position, counted from 1. If it panics inside `catch_panic` or a request,
            /// the panic goes on.
            fn ast_array_sort_by(array, compare, how) -> Pair = ArraySortBy;
            /// The next line of the standard input as `Some`, or `None` at the end (PRG-11). It gives
            /// back the stop signal of a task that was cancelled meanwhile (EFF-36).
            fn ast_read_line() -> Pair = ReadLine;
            /// The next bytes of the standard input, at most `count` and none at the end (PRG-11), or a
            /// stop signal in the same way.
            fn ast_read_bytes(count) -> Pair = ReadBytes;
            /// The next line, which the terminal does not show, as `ast_read_line` gives it.
            fn ast_read_secret() -> Pair = ReadSecret;
            /// The arguments of the program, without its name, as an array of text (PRG-12).
            fn ast_env_args() -> Word = EnvArgs;
            /// A variable of the environment as `Ok`, or `Err` with `Missing` (PRG-12).
            fn ast_env_var(name) -> Word = EnvVar;
            /// All variables of the environment, as an array of pairs (PRG-12).
            fn ast_env_vars() -> Word = EnvVars;
            /// The moment of the call in microseconds since the start of 1970 in UTC (PRG-14).
            fn ast_clock_now() -> Word = ClockNow;
            /// The microseconds of a clock that never goes back (PRG-135).
            fn ast_clock_elapsed() -> Word = ClockElapsed;
            /// `Clock.zone()` as a `Result` (PRG-135).
            fn ast_clock_zone() -> Word = ClockZone;
            /// One if the database of time zones has the name, otherwise zero (PRG-58).
            fn ast_zone_is_known(name) -> Word = ZoneIsKnown;
            /// The names of the time zones that the database lists, as an array of texts (PRG-137).
            fn ast_zone_names() -> Word = ZoneNames;
            /// The seed of the inputs that tests make up (MOD-25).
            fn ast_test_seed() -> Word = TestSeed;
            /// The seconds that a time zone is ahead of UTC at a moment, which is given in seconds
            /// since the start of 1970 in UTC (PRG-58).
            fn ast_zone_offset(name, seconds) -> Word = ZoneOffset;
            /// `count` bytes from the secure source of the system, as an array of `u8` (PRG-15).
            fn ast_random_bytes(count) -> Word = RandomBytes;
            // Cryptography (PRG-30, PRG-36, PRG-37, PRG-39). An algorithm is a text such as `sha256`, and
            // keys, messages, and signatures are arrays of `u8`. A function that can refuse its
            // arguments gives back an `Option`, without a reason.
            /// The digest of `bytes`.
            fn ast_crypto_digest(algorithm, bytes) -> Word = CryptoDigest;
            /// The HMAC of `bytes` with `key`.
            fn ast_crypto_hmac(algorithm, key, bytes) -> Word = CryptoHmac;
            /// A digest whose bytes come in parts.
            fn ast_crypto_digest_start(algorithm) -> Word = CryptoDigestStart;
            /// A digest that has more bytes, which leaves the one before it as it is.
            fn ast_crypto_digest_add(digest, bytes) -> Word = CryptoDigestAdd;
            /// What the digest is after all of its bytes.
            fn ast_crypto_digest_end(digest) -> Word = CryptoDigestEnd;
            /// `bytes` hidden with AES-256-GCM, with the 16 bytes at the end that protect them and
            /// `bound`.
            fn ast_crypto_seal(key, nonce, bound, bytes) -> Word = CryptoSeal;
            /// What `ast_crypto_seal` hid.
            fn ast_crypto_open(key, nonce, bound, bytes) -> Word = CryptoOpen;
            /// The public key of a private one.
            fn ast_crypto_public_key(kind, private) -> Word = CryptoPublicKey;
            /// The signature of `bytes`. `public` is the public key of `private`.
            fn ast_crypto_sign(algorithm, private, public, bytes) -> Word = CryptoSign;
            /// Whether `signature` is one of `bytes` with the private key of `public`.
            fn ast_crypto_verify(algorithm, public, bytes, signature) -> Word = CryptoVerify;
            /// `length` bytes that HKDF makes of a secret with SHA-256.
            fn ast_crypto_hkdf(secret, salt, info, length) -> Word = CryptoHkdf;
            /// `length` bytes that a slow function makes of a password, with an array of `u32` that
            /// says how much work it is. It works on a thread of the reactor, so other tasks run.
            fn ast_crypto_slow_key(algorithm, password, salt, costs, length) -> Pair = CryptoSlowKey;
            /// The same bytes, whose memory is overwritten when it is freed.
            fn ast_crypto_hide(bytes) -> Word = CryptoHide;
            /// Whether two arrays of bytes are the same, compared in constant time.
            fn ast_crypto_same(bytes, others) -> Word = CryptoSame;
            /// Why the pattern of `std/text/regex` is not valid, or empty text if it is (PRG-51).
            fn ast_regex_valid(pattern) -> Word = RegexValid;
            /// Whether a part of the text fits the pattern.
            fn ast_regex_is_match(pattern, text) -> Word = RegexIsMatch;
            /// The matches, `most` at most: a pair with the places of their groups in characters, and
            /// the texts between and in them.
            fn ast_regex_matches(pattern, text, most) -> Word = RegexMatches;
            /// The names of the groups of a pattern in order, or empty text for none (PRG-51).
            fn ast_regex_group_names(pattern) -> Word = RegexGroupNames;

            // Making bytes smaller and back (PRG-73).
            /// A new value that packs bytes, if `packs` is 1, or unpacks them. `encoding` is a text
            /// such as `gzip`, and `level` is 0, 1, or 2, for how much work packing is.
            fn ast_compress_start(encoding, packs, level) -> Word = CompressStart;
            /// Gives it more bytes, the last ones if `last` is 1. Gives whether it can go on.
            fn ast_compress_add(worker, bytes, last) -> Word = CompressAdd;
            /// What it made, as `Some` with an array of `u8`, or `None` if the bytes are broken.
            fn ast_compress_take(worker) -> Word = CompressTake;
            /// Why the bytes are broken, as text.
            fn ast_compress_problem(worker) -> Word = CompressProblem;
            /// The CRC-32 of bytes that come after others with the CRC-32 `before`.
            fn ast_compress_crc32(before, bytes) -> Word = CompressCrc32;

            // The request that a task of a web server answers, and what a reader of a stream gives
            // back (PRG-19, PRG-24).
            /// `http_call_handler(asked, handler)` with the handlers of the call: notes the
            /// request of the task, calls the closure with it, and gives back `Some` with the
            /// response, `None` if it was answered in parts, or the stop signal of the closure. An
            /// `Err` of the closure is an answer with the status 500, and so is a panic (PRG-100).
            fn ast_http_call_handler(asked, handler, handlers) -> Pair = HttpCallHandler;
            /// The clause of an operation stopped with this signal. If that is a panic, and the
            /// clause is of a `handle` outside of the request that runs, the program ends.
            fn ast_http_clause_stopped(clause, signal) -> Nothing = HttpClauseStopped;
            /// The request of the task, or of a task that started it, as an `Option`.
            fn ast_http_asked() -> Word = HttpAsked;
            /// The same as `ast_http_asked`, once: the request is then answered in parts.
            fn ast_http_answering() -> Word = HttpAnswering;
            /// The bytes given back for a stream, as an array of `u8`, which are then forgotten.
            fn ast_http_kept(stream) -> Word = HttpKept;
            /// Gives back bytes for a stream, which the next `ast_http_kept` gives.
            fn ast_http_keep(stream, bytes) -> Nothing = HttpKeep;
            /// Writes why a request or a connection failed to the standard error, except in a test.
            fn ast_http_write_failure(text) -> Nothing = HttpWriteFailure;

            // Numbers: reading them, checking that a number fits, converting, and the operations
            // that are not a machine instruction (TYP-43, TYP-46, TYP-47, TYP-48, TYP-53, TYP-57).
            /// One if the whole number in the text fits the type `number` (TYP-53).
            fn ast_fits(text, number) -> Word = Fits;
            /// The whole number of the type `number` in the text (TYP-53).
            fn ast_read_integer(text, number) -> Word = ReadInteger;
            /// The floating-point number of the type `number` nearest to the text (TYP-53).
            fn ast_read_float(text, number) -> Word = ReadFloat;
            /// The bits of a floating-point number as a whole number, or back: the same word, which
            /// only its type tells apart.
            fn ast_float_bits(word) -> Word = FloatBits;
            /// The nearest whole number, with a half going away from zero (TYP-47).
            fn ast_float_round(value, number) -> Word = FloatRound;
            /// A number raised to a power (TYP-47).
            fn ast_float_pow(value, power, number) -> Word = FloatPow;
            /// The sine of an angle in radians (TYP-47).
            fn ast_float_sin(value, number) -> Word = FloatSin;
            /// The cosine of an angle in radians (TYP-47).
            fn ast_float_cos(value, number) -> Word = FloatCos;
            /// The tangent of an angle in radians (TYP-47).
            fn ast_float_tan(value, number) -> Word = FloatTan;
            /// `e` raised to the number (TYP-47).
            fn ast_float_exp(value, number) -> Word = FloatExp;
            /// The natural logarithm of the number (TYP-47).
            fn ast_float_ln(value, number) -> Word = FloatLn;
            /// The logarithm of the number to the base 2 (TYP-47).
            fn ast_float_log2(value, number) -> Word = FloatLog2;
            /// The logarithm of the number to the base 10 (TYP-47).
            fn ast_float_log10(value, number) -> Word = FloatLog10;
            /// The angle in radians with this sine (TYP-47).
            fn ast_float_asin(value, number) -> Word = FloatAsin;
            /// The angle in radians with this cosine (TYP-47).
            fn ast_float_acos(value, number) -> Word = FloatAcos;
            /// The angle in radians with this tangent (TYP-47).
            fn ast_float_atan(value, number) -> Word = FloatAtan;
            /// The angle in radians of the point `(x, y)` (TYP-47).
            fn ast_float_atan2(y, x, number) -> Word = FloatAtan2;
            /// The length of the longest side of a triangle with a right angle (TYP-47).
            fn ast_float_hypot(value, other, number) -> Word = FloatHypot;
            /// How many bits of a whole number are 1 (TYP-48).
            fn ast_count_ones(value, number) -> Word = CountOnes;
            /// How many bits of a whole number are 0 before the first 1 (TYP-48).
            fn ast_leading_zeros(value, number) -> Word = LeadingZeros;
            /// How many bits of a whole number are 0 after the last 1 (TYP-48).
            fn ast_trailing_zeros(value, number) -> Word = TrailingZeros;
            /// A panic because a shift is by the width of its type or more (TYP-48).
            fn ast_shift_too_wide(count, number) -> Panic = ShiftTooWide;
        }
    };
}
