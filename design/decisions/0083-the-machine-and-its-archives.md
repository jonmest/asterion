# 0083 - The Machine: Files, Programs, Options, and Archives under `std/system`

**Date:** 2026-12-23

## Context
What a program needs of its machine was in thirteen modules at the top of the library, each with words of its own: `succeed`, `opened`, `save`, `pack_parts`, `with_optional_file`, `new_random`. A zip file was read by a function that got another function for each part, and there was nothing for tar files, for `a | b`, for a program that asks for a password, or for completion in a shell.

## Choice
- **One folder, `std/system`:** `files`, `paths`, `zip`, `tar`, `processes`, `args`, `settings`, `env`, `random`, `uuid`, `embed`, and `console`, which only tests need. `Console` itself is in the prelude. `forall` and `Arbitrary` are in `std/testing`.
- **What is done with something open stands behind its dot:** `file.read(4096)`, `process.wait()`, `archive.add(name, bytes)`. Parts are a `Stream`, and what is written in parts goes to a `Writer`. So a query can go to a file in a zip file in the answer of a service, and only a part of it is in memory.
- **`Files` has operations of its own names**, such as `read_part`, that no program calls. An operation would win over a function of the same name, and skip what that checks. Their file is an `OpenFile`, and a program has a `File` around it. `Files.write_text(path, text)` therefore replaces a whole file, and `file.write_text(text)` writes to an open one.
- **One effect for what a program writes:** `Console` has the standard error too, and bytes. `StandardError` was a second one that every service named beside it.
- **Random values are secure, and there is no other generator.** `random.seeded` can only be called by the code of a test, as `assert_panics`: a key that is made in it compiles without a word and is no secret. A simulation that needs a seed handles `Random` with a few lines of its own.
- **Pipes are made by the system.** `a.pipe(b)` starts both, and the bytes do not come through the program. All of them count for a failure, as `pipefail` does in a shell; a program that was ended because the next one read enough did not fail.
- **`wait` keeps what nobody reads,** up to the limit of the command. A program that waits for a reader who waits for the program is the best-known mistake with `subprocess` of Python, and now it cannot happen.
- **An archive is refused if two programs could see two things in it:** two files with one name or in the same bytes, another name before a file than in the list, a second name in UTF-8 that is another one, two lists, another number of files than the end says. Most tools take these and guess.
- **Links in a tar file** are made after all files, and may lead only to something in the folder, with `..` only at their start. So a link that leads through another link cannot leave the folder, which looking at the text of a path would miss. If the folder of a link is a link itself, from an archive before this one, it is measured from the place where the link really gets.
- **Unpacking does not wait for the disk.** `files.write` waits until the content is there before it replaces a file, so that a power failure leaves one whole file. For 20,000 small files of an archive this was 27 of 32 seconds, and an archive can be unpacked again. The operation `keep_file` therefore has a parameter that says which of the two is meant. Programs do not see it: whoever writes a file with `Files` gets the safe one.
- **`files.checked` keeps what it knows behind effects of its own.** A clause that uses a variable that changes, or calls a closure, takes turns with itself (`[EFF-33]`). So a task that waited for a lock kept all others from every file, also the one that had the lock and wanted to give it back, and the program stood still for ever.
- **Of what a tar file says for all files, only what is read is kept.** 150 MB of names that nobody knows took 1.2 GB of memory, and now 26 MB.
- **An archive never gets broken without a word.** The size of a file stands before its bytes in a tar file. If a log gets shorter while it is added, and the program goes on, the next file would be read as the rest of the log. So everything after it fails, also the end. A zip file only leaves the broken file out, because its list comes last. Two tasks that add files at once would mix their bytes, and are a panic.
- **What two modules have to do with each other is in a file of its own** that no module imports, as decision 0080 has it for dates in JSON: `Uuid` in JSON, and dates, UUIDs, and secrets as options. So a small command does not read the formats, and is checked faster than before.
- **An option can be a `Secret`,** such as a token from a variable. What is wrong with it is told without its text.
- **A mistake in the settings has its line and column.** Each file is read a second time as the record of the program, only to learn where each mistake is; what the sources say together decides whether it is one.
- **The shell asks the program** what can come next, with the variable `ASTERION_COMPLETE`. A file with all options for each shell would be wrong after each update.
- **Bytes that are no UTF-8** in arguments and variables are written as in the paths of `Files`. So the name of a file stays that of the file, also for a program that gets it. Before, they became `U+FFFD`, and the name was that of no file.

## What we did not choose
- **`random.checked_between` and `checked_text`.** They are an `if` before the call, and the warning about a value from outside says so.
- **Names that several modules have:** `Place` is that of a message in Kafka, and `Input` that of a page. So a folder that each user has is a `UserFolder`, and what a program reads a `ProcessInput`.
- **`tar` and `zip` as one module** with a form as a parameter. A tar file has no list, so nobody can ask it for one file by its name.
- **`Decode` for `args`.** An option is read from one text, and its message has to say what was typed where; a type of a program says how with one line, `args.value(parse)`.
- **Holes in files of a tar file.** GNU `tar` and `pax` have five forms for them. They are refused, not read as zeros without a word.
- **A second generator for games** that is faster. The runtime library asks the system for 128 numbers at once, so a roll of a die takes no longer than with one.
- **Failing for unknown variables** such as `SHOP_PROT`. Kubernetes gives each service variables of the same form, such as `SHOP_SERVICE_HOST`.

## Consequences
- 13 modules at the top are gone. `stdlib/moved.txt` says where each name is now.
- Two public suites pass whole: those of Go for zip and for tar, and files that Info-ZIP, 7-Zip, `jar`, GNU tar, and Python made.
- Copying a file takes a quarter of the processor time that it took, because bytes are read as whole words. An array still has eight bytes for each byte, so `tar` of 1.4 GB takes 14 s and GNU `tar` 2 s. Compression takes most of the time for `.tar.gz` and zip.
- `Console.input()` and `Console.output()` need no import, so every program reads the 500 lines of `std/core/stream`. Checking a program of one line takes an eighth longer than before (0.26 s for 0.23 s with the compiler that tests use), and one that reads options and files a sixth less (0.60 s for 0.71 s).
- The runtime library passes on `PATH`, folders, and arguments as bytes, and has new operations for `Console`, `Env`, and replacing a file.

## Reconsider if
- `Array[u8]` gets a form of its own with one byte for each element. Then parts of files cost nothing worth looking at.
- Somebody needs the holes, or a file of a tar file that is written while it grows.
- Programs for Windows are built: it has no process groups, no `SIGHUP`, and other names for files.
