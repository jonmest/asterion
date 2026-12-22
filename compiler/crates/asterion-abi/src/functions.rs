//! The functions of the runtime library that compiled code calls.
//!
//! All parameters and results are words. A function borrows an argument unless its description says
//! that it takes it: then the caller gives up its reference. A result that is an object is new: the
//! caller owns it.
//!
//! To add a function, add one line to the list in [`with_runtime_functions`], and write the function
//! with the same name and parameters in `exports.rs` of the runtime library, which checks both.

/// Calls the macro `$then` with the list of all functions of the runtime library, in the order of
/// their table. Each line is `fn name(parameters) -> result = Variant;`, where the result is
/// `Nothing`, `Word`, `Pair` (a value and a stop signal), or `Panic`.
#[macro_export]
macro_rules! with_runtime_functions {
    ($then:ident) => {
        $then! {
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
            fn ast_async_sleep(closure, millis) -> Pair = AsyncSleep;
            /// `async.scope(body)` with the handlers of the call and the key of `Async`. `objects`
            /// is 1 if the result is an object (EFF-21).
            fn ast_async_scope(body, handlers, key, objects) -> Pair = AsyncScope;
            /// `async.spawn(scope, task)`: a new task. `objects` is 1 if its result is an object.
            fn ast_async_spawn(scope, task, objects) -> Pair = AsyncSpawn;
            /// `async.start(scope, task)`: starts a task that nothing waits for.
            fn ast_async_start(scope, task) -> Pair = AsyncStart;
            /// `async.wait(task)`.
            fn ast_async_wait(task) -> Pair = AsyncWait;
            /// `async.check()` with the handlers of the call and the key of `Async` (EFF-36).
            fn ast_async_check(handlers, key) -> Pair = AsyncCheck;
            /// `async.timeout(limit, body)`, which gives back an `Option` (EFF-46).
            fn ast_async_timeout(millis, body, handlers, key, objects) -> Pair = AsyncTimeout;
            /// `async.simulate(body)` (EFF-24). `system` is the handler of `Async` of the system,
            /// whose clause it uses with a scheduler of its own.
            fn ast_async_simulate(body, handlers, key, system) -> Pair = AsyncSimulate;
            /// `async.lock()` (EFF-47).
            fn ast_async_lock() -> Word = AsyncLock;
            /// `async.alone(lock, body)` with the handlers of the call and the key of `Async`.
            fn ast_async_alone(lock, body, handlers, key) -> Pair = AsyncAlone;
            /// `async.channel(scope, capacity)` (EFF-23).
            fn ast_async_channel(scope, capacity) -> Pair = AsyncChannel;
            /// `async_send(channel, value)`, which gives back whether the value went in. `objects`
            /// is 1 if the value is an object.
            fn ast_async_send(channel, value, objects) -> Pair = AsyncSend;
            /// `async.receive(channel)`, which gives back an `Option`.
            fn ast_async_receive(channel) -> Pair = AsyncReceive;
            /// `async.close(channel)`.
            fn ast_async_close(channel) -> Nothing = AsyncClose;
            /// `async.try_send(channel, value)`.
            fn ast_async_try_send(channel, value, objects) -> Word = AsyncTrySend;
            /// `async.publisher(scope)` (EFF-48).
            fn ast_async_publisher(scope) -> Word = AsyncPublisher;
            /// `async.subscribe(publisher, capacity)`.
            fn ast_async_subscribe(publisher, capacity) -> Pair = AsyncSubscribe;
            /// `async.publish(publisher, value)`.
            fn ast_async_publish(publisher, value, objects) -> Nothing = AsyncPublish;
            /// `async.subscribers(publisher)`.
            fn ast_async_subscribers(publisher) -> Word = AsyncSubscribers;
            /// Deferred code with effects starts: its task is not cancelled until it ends (EFF-36).
            fn ast_defer_enter() -> Nothing = DeferEnter;
            /// Deferred code with effects ended, in a block that the stop with `value` and `signal`
            /// leaves, or none if `signal` is 0. Gives back the stop signal of the task if it was
            /// cancelled while the code ran, and then lets go of `value` if it is an object.
            fn ast_defer_leave(value, signal) -> Pair = DeferLeave;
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
            /// Writes text and a line break to standard output.
            fn ast_print_line(text) -> Nothing = PrintLine;
            /// Writes text to standard output.
            fn ast_print(text) -> Nothing = Print;
            /// Writes text and a line break to the standard error, in one piece (PRG-33).
            fn ast_print_error_line(text) -> Nothing = PrintErrorLine;
            /// One if the standard error is a terminal (PRG-33).
            fn ast_is_error_terminal() -> Word = IsErrorTerminal;
            /// `Inspect.tasks()`: what every task does now, as text (PRG-55).
            fn ast_inspect_tasks() -> Word = InspectTasks;
            /// `Inspect.processor(time)`: the profile, or why there is none, as a `Result` (PRG-56).
            fn ast_inspect_processor(millis) -> Pair = InspectProcessor;
            /// `Inspect.memory()`: the profile of the objects that live, as bytes (PRG-57).
            fn ast_inspect_memory() -> Word = InspectMemory;
            /// `Inspect.numbers()`: a new `Numbers` (PRG-57).
            fn ast_inspect_numbers() -> Word = InspectNumbers;
            /// A panic with a message (EXP-34).
            fn ast_panic(message) -> Panic = Panic;
            /// A panic because a result does not fit its type (TYP-43). `number` is the code of the
            /// type, and `place` is text or zero.
            fn ast_overflow(number, place) -> Panic = Overflow;
            /// A panic because of a division by zero (TYP-44). `place` is text or zero.
            fn ast_division_by_zero(place) -> Panic = DivisionByZero;
            /// A panic because an array has no element there (EXP-42). `place` is text or zero.
            fn ast_no_element(position, length, place) -> Panic = NoElement;
            /// Two texts after each other, as new text.
            fn ast_text_join(left, right) -> Word = TextJoin;
            /// Three texts after each other, as new text: a template of more parts needs fewer
            /// steps between, which each copy what came before.
            fn ast_text_join_three(first, second, third) -> Word = TextJoinThree;
            /// The text of a whole number of the type `number` (TYP-50).
            fn ast_integer_text(value, number) -> Word = IntegerText;
            /// The text of a floating-point number of the type `number`, given by its bits (TYP-50).
            fn ast_float_text(bits, number) -> Word = FloatText;
            /// The text of a floating-point number as a failure message shows it: as JavaScript
            /// writes the number, with no `.0` and no sign for zero.
            fn ast_float_shown(bits, number) -> Word = FloatShown;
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
            /// The lines of the text, each ending with a line end.
            fn ast_text_lines(text) -> Word = TextLines;
            /// The text without spaces, tabs, and line ends at the start.
            fn ast_text_trim_start(text) -> Word = TextTrimStart;
            /// The text without spaces, tabs, and line ends at the end.
            fn ast_text_trim_end(text) -> Word = TextTrimEnd;
            /// The texts of an array with a separator between them, or a panic if that is too long.
            fn ast_text_join_parts(separator, parts) -> Pair = TextJoinParts;
            /// The text repeated a number of times, or a panic if that is too long.
            fn ast_text_repeat(text, count) -> Pair = TextRepeat;
            /// The text with its characters in the opposite order.
            fn ast_text_reverse(text) -> Word = TextReverse;
            /// The text with the escapes of a string of JSON, or the text itself if it needs none.
            fn ast_text_json_escaped(text) -> Word = TextJsonEscaped;
            /// A value of `Json` of `std/json` as text without spaces, written into one buffer.
            fn ast_json_text(json) -> Word = JsonText;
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
            /// Takes an array out of its place in `object`, right before it changes (`places.rs`).
            fn ast_empty_place(object, path, position) -> Nothing = EmptyPlace;
            /// A copy of an array, ordered by a closure that gives an `Ordering`, whose variant
            /// `Greater` is at position `greater`. Equal elements keep their order.
            fn ast_array_sort_by(array, compare, greater) -> Word = ArraySortBy;
            /// The next line of the standard input as `Some`, or `None` at the end (PRG-11). It gives
            /// back the stop signal of a task that was cancelled meanwhile (EFF-36).
            fn ast_read_line() -> Pair = ReadLine;
            /// The rest of the standard input, as text (PRG-11), or a stop signal in the same way.
            fn ast_read_all() -> Pair = ReadAll;
            /// The arguments of the program, without its name, as an array of text (PRG-12).
            fn ast_env_args() -> Word = EnvArgs;
            /// A variable of the environment as `Ok`, or `Err` with `Missing` (PRG-12).
            fn ast_env_var(name) -> Word = EnvVar;
            /// The moment of the call in milliseconds since the start of 1970 in UTC (PRG-14).
            fn ast_clock_now() -> Word = ClockNow;
            /// One if the database of time zones has the name, otherwise zero (PRG-58).
            fn ast_zone_is_known(name) -> Word = ZoneIsKnown;
            /// The seconds that a time zone is ahead of UTC at a moment, which is given in seconds
            /// since the start of 1970 in UTC (PRG-58).
            fn ast_zone_offset(name, seconds) -> Word = ZoneOffset;
            /// `count` bytes from the secure source of the system, as an array of `u8` (PRG-15).
            fn ast_random_bytes(count) -> Word = RandomBytes;
            // Cryptography (PRG-30, PRG-36 to PRG-41). An algorithm is a text such as `sha256`, and
            // keys, messages, and signatures are arrays of `u8`. A function that can refuse its
            // arguments gives back an `Option`, without a reason.
            /// The digest of `bytes`.
            fn ast_crypto_digest(algorithm, bytes) -> Word = CryptoDigest;
            /// The HMAC of `bytes` with `key`.
            fn ast_crypto_hmac(algorithm, key, bytes) -> Word = CryptoHmac;
            /// A digest whose bytes come in parts. `keyed` is 1 for the HMAC with `key`.
            fn ast_crypto_digest_start(algorithm, key, keyed) -> Word = CryptoDigestStart;
            /// A digest that has more bytes, which leaves the one before it as it is.
            fn ast_crypto_digest_add(digest, bytes) -> Word = CryptoDigestAdd;
            /// What the digest is after all of its bytes.
            fn ast_crypto_digest_end(digest) -> Word = CryptoDigestEnd;
            /// `bytes` hidden, with the 16 bytes at the end that protect them and `bound`.
            fn ast_crypto_seal(algorithm, key, nonce, bound, bytes) -> Word = CryptoSeal;
            /// What `ast_crypto_seal` hid.
            fn ast_crypto_open(algorithm, key, nonce, bound, bytes) -> Word = CryptoOpen;
            /// The public key of a private one.
            fn ast_crypto_public_key(kind, private) -> Word = CryptoPublicKey;
            /// The signature of `bytes`. `public` is the public key of `private`.
            fn ast_crypto_sign(algorithm, private, public, bytes) -> Word = CryptoSign;
            /// Whether `signature` is one of `bytes` with the private key of `public`.
            fn ast_crypto_verify(algorithm, public, bytes, signature) -> Word = CryptoVerify;
            /// The secret that a private key and the public key of someone else have in common.
            fn ast_crypto_agree(kind, private, public) -> Word = CryptoAgree;
            /// `length` bytes that HKDF makes of a secret.
            fn ast_crypto_hkdf(algorithm, secret, salt, info, length) -> Word = CryptoHkdf;
            /// `length` bytes that a slow function makes of a password, with an array of `u32` that
            /// says how much work it is. It works on a thread of the reactor, so other tasks run.
            fn ast_crypto_slow_key(algorithm, password, salt, costs, length) -> Pair = CryptoSlowKey;
            /// The same bytes, whose memory is overwritten when it is freed.
            fn ast_crypto_hide(bytes) -> Word = CryptoHide;
            /// Whether two arrays of bytes are the same, compared in constant time.
            fn ast_crypto_same(bytes, others) -> Word = CryptoSame;
            /// Why the pattern of `std/regex` is not valid, or empty text if it is (PRG-51).
            fn ast_regex_valid(pattern) -> Word = RegexValid;
            /// The character offsets of the matches of a pattern in a text, as pairs (PRG-51).
            fn ast_regex_find_all(pattern, text) -> Word = RegexFindAll;
            /// Pairs of the offsets of the groups of the first match in characters, or -1 (PRG-51).
            fn ast_regex_capture(pattern, text) -> Word = RegexCapture;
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
            /// `Err` of the closure is an answer with the status 500.
            fn ast_http_call_handler(asked, handler, handlers) -> Pair = HttpCallHandler;
            /// The request of the task, or of a task that started it, as an `Option`.
            fn ast_http_asked() -> Word = HttpAsked;
            /// The same as `ast_http_asked`, once: the request is then answered in parts.
            fn ast_http_answering() -> Word = HttpAnswering;
            /// The bytes given back for a stream, as an array of `u8`, which are then forgotten.
            fn ast_http_kept(stream) -> Word = HttpKept;
            /// Gives back bytes for a stream, which the next `ast_http_kept` gives.
            fn ast_http_keep(stream, bytes) -> Nothing = HttpKeep;

            // Files and the network (PRG-13, PRG-17). An operation that can fail gives back a
            // `Result`. One that waits gives back the stop signal of a task that was cancelled
            // meanwhile (EFF-36).
            /// `Files.open(path, mode)`.
            fn ast_files_open(path, mode) -> Pair = FilesOpen;
            /// `Files.read(file, count)`.
            fn ast_files_read(file, count) -> Pair = FilesRead;
            /// `Files.read_line(file)`.
            fn ast_files_read_line(file) -> Pair = FilesReadLine;
            /// `Files.write(file, bytes)`.
            fn ast_files_write(file, bytes) -> Pair = FilesWrite;
            /// `Files.seek(file, position)`.
            fn ast_files_seek(file, position) -> Pair = FilesSeek;
            /// `Files.close(file)`.
            fn ast_files_close(file) -> Nothing = FilesClose;
            /// `Files.info(path)`.
            fn ast_files_info(path) -> Pair = FilesInfo;
            /// `Files.list(path)`.
            fn ast_files_list(path) -> Pair = FilesList;
            /// `Files.create_folder(path)`.
            fn ast_files_create_folder(path) -> Pair = FilesCreateFolder;
            /// `Files.rename(from, to)`.
            fn ast_files_rename(from, to) -> Pair = FilesRename;
            /// `Files.remove(path)`.
            fn ast_files_remove(path) -> Pair = FilesRemove;
            /// `FileSystem.entries(path)` (PRG-53).
            fn ast_files_entries(path) -> Pair = FilesEntries;
            /// `FileSystem.permissions(path)`.
            fn ast_files_permissions(path) -> Pair = FilesPermissions;
            /// `FileSystem.set_permissions(path, permissions)`.
            fn ast_files_set_permissions(path, permissions) -> Pair = FilesSetPermissions;
            /// `FileSystem.create_temporary_folder()`.
            fn ast_files_create_temporary_folder() -> Pair = FilesCreateTemporaryFolder;
            /// `Net.listen(address)`.
            fn ast_net_listen(address) -> Pair = NetListen;
            /// `Net.accept(listener)`.
            fn ast_net_accept(listener) -> Pair = NetAccept;
            /// `Net.connect(address)`.
            fn ast_net_connect(address) -> Pair = NetConnect;
            /// `Net.read(connection, count)`.
            fn ast_net_read(connection, count) -> Pair = NetRead;
            /// `Net.write(connection, bytes)`.
            fn ast_net_write(connection, bytes) -> Pair = NetWrite;
            /// `Net.close(connection)`.
            fn ast_net_close(connection) -> Nothing = NetClose;
            /// `Net.stop(listener)`.
            fn ast_net_stop(listener) -> Nothing = NetStop;
            // The web (PRG-18, PRG-19): servers, answers and bodies in parts, and the client.
            /// `HttpServer.listen(address)`.
            fn ast_http_listen(address) -> Pair = HttpListen;
            /// `HttpServer.next(server)`.
            fn ast_http_next(server) -> Pair = HttpNext;
            /// `HttpServer.answer(asked, response)`.
            fn ast_http_answer(asked, response) -> Pair = HttpAnswer;
            /// `HttpServer.stop(server)`.
            fn ast_http_stop(server) -> Nothing = HttpStop;
            /// `HttpParts.listen(address)`.
            fn ast_http_parts_listen(address) -> Pair = HttpPartsListen;
            /// `HttpParts.answer(asked, status, headers)`.
            fn ast_http_parts_answer(asked, status, headers) -> Pair = HttpPartsAnswer;
            /// `HttpParts.send(request)`.
            fn ast_http_parts_send(request) -> Pair = HttpPartsSend;
            /// `HttpParts.write(writer, bytes)`.
            fn ast_http_parts_write(writer, bytes) -> Pair = HttpPartsWrite;
            /// `HttpParts.end(writer)`.
            fn ast_http_parts_end(writer) -> Pair = HttpPartsEnd;
            /// `HttpParts.reply(writer)`.
            fn ast_http_parts_reply(writer) -> Pair = HttpPartsReply;
            /// `HttpParts.stop(writer)`.
            fn ast_http_parts_stop(writer) -> Nothing = HttpPartsStop;
            /// `Http.open(request)`.
            fn ast_http_open(request) -> Pair = HttpOpen;
            /// `Http.read(stream, count)`.
            fn ast_http_read(stream, count) -> Pair = HttpRead;
            /// `Http.close(stream)`.
            fn ast_http_close(stream) -> Nothing = HttpClose;
            /// `HttpsServer.listen(address, keys)`.
            fn ast_https_listen(address, keys) -> Pair = HttpsListen;
            /// `HttpsServer.listen_in_parts(address, keys)`.
            fn ast_https_listen_in_parts(address, keys) -> Pair = HttpsListenInParts;
            /// `HttpsClient.open(request, keys)`.
            fn ast_https_open(request, keys) -> Pair = HttpsOpen;
            /// `HttpSetup.listen(address, settings)`.
            fn ast_http_setup_listen(address, settings) -> Pair = HttpSetupListen;
            // The client of Postgres (PRG-28).
            /// `Postgres.open(options)`.
            fn ast_postgres_open(options) -> Pair = PostgresOpen;
            /// `Postgres.run(pool, within, query)`.
            fn ast_postgres_run(pool, within, query) -> Pair = PostgresRun;
            /// `Postgres.begin(pool, within, isolation)`.
            fn ast_postgres_begin(pool, within, isolation) -> Pair = PostgresBegin;
            /// `Postgres.commit(transaction)`.
            fn ast_postgres_commit(transaction) -> Pair = PostgresCommit;
            /// `Postgres.finish(transaction)`.
            fn ast_postgres_finish(transaction) -> Nothing = PostgresFinish;
            /// `Postgres.close(pool)`.
            fn ast_postgres_close(pool) -> Nothing = PostgresClose;
            // The client of Kafka (PRG-31).
            /// `Kafka.open(options)`.
            fn ast_kafka_open(options) -> Pair = KafkaOpen;
            /// `Kafka.send(client, messages)`.
            fn ast_kafka_send(client, messages) -> Pair = KafkaSend;
            /// `Kafka.join(client, group)`.
            fn ast_kafka_join(client, group) -> Pair = KafkaJoin;
            /// `Kafka.next(member)`.
            fn ast_kafka_next(member) -> Pair = KafkaNext;
            /// `Kafka.done(member, place)`.
            fn ast_kafka_done(member, place) -> Nothing = KafkaDone;
            /// `Kafka.leave(member)`.
            fn ast_kafka_leave(member) -> Pair = KafkaLeave;
            /// `Kafka.close(client)`.
            fn ast_kafka_close(client) -> Nothing = KafkaClose;

            // Numbers: reading them, checking that a number fits, converting, and the operations
            // that are not a machine instruction (TYP-43, TYP-46, TYP-47, TYP-48, TYP-53, TYP-57).
            /// One if the whole number in the text fits the type `number` (TYP-53).
            fn ast_fits(text, number) -> Word = Fits;
            /// The whole number of the type `number` in the text (TYP-53).
            fn ast_read_integer(text, number) -> Word = ReadInteger;
            /// The floating-point number of the type `number` nearest to the text (TYP-53).
            fn ast_read_float(text, number) -> Word = ReadFloat;
            /// The converted number as an `Option`, given the types `from` and `to` (TYP-46).
            fn ast_try_convert(value, from, to) -> Word = TryConvert;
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
            /// A panic because a shift is by the width of its type or more (TYP-48).
            fn ast_shift_too_wide(count, number) -> Panic = ShiftTooWide;
            /// `ast_text_replace`, but `None` when the text cannot be that long (TYP-62).
            fn ast_text_replace_checked(text, part, by) -> Word = TextReplaceChecked;
            /// `ast_text_repeat`, but `None` when the text cannot be that long (TYP-62).
            fn ast_text_repeat_checked(text, count) -> Word = TextRepeatChecked;
            /// `ast_text_pad_start`, but `None` when the text cannot be that long (TYP-62).
            fn ast_text_pad_start_checked(text, count, fill) -> Word = TextPadStartChecked;
            /// `ast_text_pad_end`, but `None` when the text cannot be that long (TYP-62).
            fn ast_text_pad_end_checked(text, count, fill) -> Word = TextPadEndChecked;
        }
    };
}
