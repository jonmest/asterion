# 0092 - Files with Keys, and What Is Amazon's

**Date:** 2026-12-24

**Status:** Accepted. It replaces the part of decision 0050 about object storage, and what decision 0037 says about where the client of DynamoDB is and what is derived for it.

## Context
The library had `std/objects`, `std/aws`, and `std/dynamo`, 4,323 lines. Programs that people would write with them went wrong or slowly:
- A large file went out one part after the other, came back in requests of 4 MiB, and was tried again from the beginning of a part. 400 MB came in 6 to 8 seconds from a server on the same machine that gives them in one.
- An object that was written in parts had no sum, so nobody found out that a byte of it was changed.
- `Objects.delete("")` asked the server to remove the bucket. The functions refused such keys, and the operations, which have the same names, did not.
- Keys came only from variables, a container, and a virtual machine. `~/.aws`, a role for who has other keys, and a program in Kubernetes were left out, and a clock that was wrong by minutes ended every request.
- A program could not log, measure, or trace what it does with its storage.
- DynamoDB is one product of one company, and it stood beside HTTP and files. Two names after `deriving` were only for it, and the compiler knew them.

## Choice
- **S3 stays in the library, and DynamoDB is a package.** Every object storage speaks the protocol of S3, those of other companies and those that people run themselves. `packages/dynamodb` uses only what is public. `std/cloud/aws` stays, because the signatures belong to the protocol of S3.
- **`deriving (Codec)` makes an item of a record.** `ToAttribute` and `FromAttribute` are gone from the compiler. A package of a stranger has to do with `Encode`, `Decode`, and `Shaped` what a part of the library can do, and two things were missing for this, which every format can use: the shape `NumericText` tells the digits of a `Decimal` from a text, and a variant whose values have no names says the shapes of those. With them, a `Set` becomes a set and money a number wherever they are in a record.
- **An operation takes an `ObjectKey`**, which only the check makes. So nobody can forget it, a handler of a program neither.
- **An answer stays open while it is read.** A request for each 4 MiB made reading slow: 400 MB from MinIO on the same machine took 3 seconds as a stream, and now 0.4 to 1. As a file they take 0.8 to 1.6 seconds in place of 3.3, and sending them takes 4.6 in place of 7.2. On a line with 20 MB per second for each connection, four at once send a file 3.7 times as fast as one after the other. If the connection breaks, a new request asks for the rest of the same version.
- **Parts go out four at a time**, of 8 MiB. More at once are faster only for who has a very fast line, and all of them are in memory.
- **Sums that the servers know.** An object that is written at once has `x-amz-checksum-sha256`, and one in parts a CRC-32 of the whole, which can be put together from those of its parts. The servers compare them, and give them back to who reads. Before, the digest was in the metadata, where only our client looked.
- **The look before a write with a condition stays.** Garage 2.1 ignores conditions and says nothing. So the version in an answer is compared here as well, and a write with a condition needs keys that may read.
- **A copy without something new leaves the metadata to the server.** Sending back what we read lost what `About` does not have, such as the language, and wrote the metadata of other programs in our form.
- **A list that is not whole is a failure.** Some servers say that there is more and not where. Stopping there quietly would let a mirror remove what it did not see.
- **After lost answers to a write with a condition, the failure is `Other`.** `CanRetry` says that nobody tries it again: the second try would find the object of the first one, and say that somebody else wrote it. `finish` can be called again, because the id of the upload has the mark of the object.
- **Beginning an upload can be cancelled.** Waiting for its id would keep every time limit from working when the server is silent. What can stay behind is the name of an upload without parts, which costs nothing.
- **Some keys of others cannot be read.** AWS takes `/a` and `a//b`, and other servers refuse them or read them as another key. A list shows an object with such a key, and every other function refuses it.
- **The folder is for development.** An object is a plain file at its key, so an editor can open it. What a file cannot say about itself is in `.objects`. The alternative, a file with a digest for a name, needs no `%` in names, and nobody finds anything in it.
- **The memory and the folder refuse what a server refuses**, such as a part that is too small, and in the same words. The same programs, made at random, run against all three and have to print the same.
- **`aws.connect` looks once, at the beginning.** A program without keys fails when it starts, and not with its first request. One task renews keys, so no request waits for it.
- **Profiles that need a browser (SSO) or another program are refused**, with a message that says which command writes their keys into a file. The one needs a cache that only the tools of AWS describe, and the other lets a file of settings start programs.

## What it costs
- An `Array[u8]` takes eight bytes for each byte today, so the parts that are in memory at the same time are up to 500 MB while a large file goes out over a slow line, and 275 MB while it comes back. The old library needed 155 MB. With `at_once: 1`, it is 290 MB. A stream that is read needs 7 MB. When arrays of bytes have a form of their own, all of this is an eighth.
- `NumericText` is a new variant of `Shape`, so a `match` over all of them needs a line.
- Reading an object that is written meanwhile fails with `Changed` only if the connection breaks as well. Otherwise it is the old one to its end.
- A `Set` in a package that reads and writes attributes is found by walking through value and shape together, which costs a second pass over each item. The network costs a thousand times more.

## What was tried
MinIO, Garage 2.1, the Versity gateway, and RustFS do the same with every program (`just check-storage`), except that Garage ignores conditions. MinIO answers a page of one entry with the object whose key is the beginning, if there is one, and says that it is the last page. SeaweedFS does not compare the versions of parts and shows folders that are empty, and is not in the checks. DynamoDB is tried with the server that AWS gives for tests (`just check-dynamodb`). AWS itself was not tried: signatures are compared with the published examples and the tests of the clients of AWS.

## What we did not choose
- **`std/cloud/storage` without S3 in a name.** `connect_s3` says the protocol, because the storage of Google and that of Microsoft have others.
- **Removing many objects with one request.** Some servers want MD5 for it, and removing them side by side is fast enough: `async.map` does it.
- **Versions, rules, and permissions of a bucket.** They are set up once, with the tools of the server.

## Reconsider if
- A trait can apply to all types that have another one. Then `${}` in `expr` takes every type with `Encode` without `dynamodb.value(..)`.
