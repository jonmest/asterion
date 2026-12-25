# 0094 — What a Stranger Sees of the Library

**Date:** 2026-12-25

**Status:** Decided. It continues [decision 0057](0057-documentation.md).

## Context
The page of a module in `asterion doc` listed every public name in the same way. Someone who wanted to send a message with Kafka met `KafkaMember` and `KafkaNotice` first: more than 30 types of the library are public only because operations of an effect name them, and so a handler of the effect needs them. Operations that every program calls, such as `Clock.now` and `Files.move`, were on no page. A function was shown as `http.header`, which nobody writes: code has `request.header("host")` or `Request.header`.

Searching compared words with names and comments. `asterion doc send mail` answered with a channel between tasks, and `asterion doc run something every minute` with nothing at all.

## Choice
- **The comment says who something is for.** One that begins with "For a handler of" makes the name go to the last line of the page. "Its operations are for a handler" in the comment of an effect takes its operations from the page. Both sentences help a reader anyway, also in an editor and in the code, so no mark is needed that only a tool understands. Whoever has the name, from a message or from code, finds all of it.
- **A name is shown as code writes it.** Its place is known from its first parameter and its result. Whether a function is called with its effect or with its module can be both, as in `Files.read_text` and `log.info`, and then what the examples and the code of the library do more often decides.
- **What people want to do is a list, `stdlib/tasks.txt`.** It has their words and the names that do it. The comments cannot have these words: nobody writes "goroutine" above `async.map`, and what the library does not have has no comment at all. That there is nothing, and what to do then, is the most useful line of all, because the search ends there. A test looks for each phrase and each name, so the list cannot point to something that is gone.
- **`docs/4-library.md` stays complete**, for those who write handlers and for tools.

## What we did not choose
- **Making the types private to their package.** A handler of a program could not name them, and tests with a handler of their own are what effects are for.
- **A module of its own for them**, such as `std/net/kafka/handler`. `std/cloud/storage/handler` is one, for an effect that others are expected to handle. For each of the other effects it would be a module that hardly anybody imports.
- **A search that knows what words mean**, with synonyms or a model. It would answer differently after each change, and nobody could correct one answer.
