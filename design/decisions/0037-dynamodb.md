# 0037 — DynamoDB Is an Effect on `Http`

**Date:** 2026-12-22

**Status:** Accepted. Since decision 0092, the client is the package `dynamodb`, `std/aws` is `std/cloud/aws`, and nothing is derived for it but `Encode` and `Decode`.

## Context
Many services on AWS keep their data in DynamoDB. Its protocol is JSON over HTTPS with a signature on each request. The standard library has the client for HTTPS and JSON on both targets.

## Choice
- **The client is written in Asterion**, in `std/dynamo`. `connect` handles the effect `Dynamo` with `Http`, `Async`, `Clock`, and `Random`, so it works on both targets, a program needs no other start program, and a test can play the server with an own handler of `Http`.
- **Two functions of cryptography are new**, SHA-256 and HMAC-SHA-256, in the public module `std/crypto/digest`, because others need them too, as for the signatures of webhooks. Natively they are those of `ring`, which the runtime library has already, and on JavaScript those of `node:crypto`.
- **Keys and signatures are a module of their own**, `std/aws`. Nothing in it is about DynamoDB, and it is tested with the examples that AWS publishes.
- **`ToAttribute` and `FromAttribute` can be derived**, for records and sum types. `Encode` and `Decode` are not enough: JSON has no sets and no bytes, an `i64` is text in it, and a `Json.Number` is an `f64`, which loses digits. The compiler writes the two with the code that it has for `Encode` and `Decode`.
- **A write is a value.** `put`, `update`, `delete`, and `check` make a `Write`, `only_if` adds a condition, and it goes to `write` or, with others, to `transact_write`. So there is one way to say a write, alone and in a transaction.
- **Every word in `expr"..."` is sent as a placeholder**, not only what stands in a `${}`. DynamoDB reserves more than 500 words, such as `name`, `count`, and `status`, and a program would meet that only when it runs.
- **Only what can be done twice is sent again** when no answer came. The SDKs of AWS send everything again, so a counter can count twice, and a condition can fail because of the first try.

## Costs
- No package is new. `asterion-start-plain` is 2,098,608 bytes, 16,384 more than before, for the two functions of `ring`. The other start programs had them already and keep their size.
- The JSON of a large page is read by code in Asterion.
- `asterion` holds three more modules, about 1,900 lines.

## What we did not choose
- **The SDK of AWS for Rust.** It has a client, a signature, and types of its own next to those we have, needs another start program, and does not work on JavaScript.
- **A number as `f64`, as other clients on JavaScript have it.** DynamoDB keeps 38 digits.
- **Leaving the names of tables to types.** A table has no form that the compiler could know, and one table often has items of several types.

## Reconsider if
- A service has its keys from a file with a token, as in Kubernetes (`AWS_WEB_IDENTITY_TOKEN_FILE`, `AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE`). They need `Files`, and the first one a request to another service. `options_from_env` says that they are not supported.
- Another service of AWS is added. `std/aws` is ready for it.
