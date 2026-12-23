# 0069 — One Effect for Files, and What It Can Do

**Date:** 2026-12-23

**Status:** built. It takes the place of the part of [0044](0044-command-line-programs.md) about `FileSystem`, walking, and names that are not UTF-8.

## Context
The library could not do what people know from other languages: read and write one file at once, go through a large file, make links, lock, watch a folder, copy one, or find files by a pattern. What it could do was in two effects, `Files` and `FileSystem`, and in functions beside them, and nobody could say from the name of a thing where it was. A backup stopped at the first name that is not UTF-8.

## Decided
- **One effect, `Files`, with 39 operations.** `FileSystem` was kept apart so that a handler of `Files` would need no more clauses. There were 5 such handlers outside of the library, with 60 clauses, and none of `FileSystem`. None of the 5 needed a handler of its own: `files.in_memory` and the new `files.checked` do the same in 1 to 6 lines. Nobody has to write a clause for each operation, so their number is no cost, and the two names were one for everybody who reads a signature.
- **No effect for reading only.** 13 of 36 functions in the examples and the library that use files only read, 8 only write, 4 do both, and 11 pass the effect on. With two effects, all of them would name one or both, people would again have to know what is where, and `open`, whose mode says what it does, would have to be two operations. What a program wants to show is said once, around it: `with files.only_reading` lets nothing through that changes something, also in the code of others. It is checked when the program runs, and `asterion audit` still says `Files`.
- **`for` goes through a `Stream` of `std/files`**, as it does through a channel. `next` of `Iter` has no effects, so lines of a file could not be one. A stream is a function that gives the next value. It holds the file, so the file is closed when the loop ends in any way.
- **`FileError` says what was tried.** `cannot move `a` to `b/c`: the folder for it does not exist` names both paths, the attempt, and the reason in plain words. Before, the text had one path and, for rare problems, the words of Node, which nothing here uses any more.
- **A name that is not UTF-8 is text.** Each byte that does not fit is a zero character and two digits. No path of Linux has a zero character, so there is one text for each path, it leads back, and it survives JSON. A type for paths would be right too, and would be in every signature and in front of every person for a thing that most never see. Characters that look like the name, as other languages put there, do not lead back. Only bytes from `80` on are read in this way, so no text can hide a `/` or `..`.
- **`paths.join` never leaves its first path**, and one name stands for paths from outside. `path.join("/srv/files", name)` was `/etc/passwd` for that name, as in Python. Now it is below the folder, as in Go. `..` stays, because programs use it on purpose. `inside` is for a name that somebody else sends: `paths.inside` for the text, `Files.inside` for links as well, and both give `None` in place of a path that leads out.
- **Names follow the design of the whole library** where nothing speaks against it: the module is `std/paths`, because everybody has a variable `path`, types say what they are of alone (`FileInfo`, `FileEntry`, `LockKind`), `_now` does not wait, and no operation has the name of a function that checks more. Three things are other than there. `FileError` has `tried`, and `NoFolder` beside `NotFound`. A `FileChange` is a record, because every program wants its path whatever happened, and a move is two changes, because no system tells moves in every case. `checked` gets a problem and not only yes or no, so that a test can play every failure at every moment, for which `failing` is the short form.
- **Nothing follows a link by accident.** A walk, a copy, and a removal open each folder from the one above it (`openat` with `O_NOFOLLOW`), so a link that somebody puts there between looking and opening leads nowhere. A named pipe is told apart, and `open` refuses it instead of waiting.
- **Small pieces are written together only by `save`.** Nobody sees that file before its end, and its end can fail. With another mode, others would miss what was written, and the last failure could only come from `close`, where nobody looks.
- **A copy has the permissions of the file**, without the umask. Before, a new copy was as every new file, or private if the file was. A program that was copied could not be run.
- **Locks are those of `flock`**: they belong to an open file and end with it, however the program ends. The system would let a thread wait for one, which could not be stopped with its task, so waiting looks again after 1 to 50 ms.
- **A watch compares.** `inotify` says that something happened with a name. What the program gets is the difference between what was there and what is, for all names of one moment. So a file that `save` replaces is one change, a file that came and went is none, and events that the system lost are made up for. macOS and Windows can be made to say the same.
- **Files of a page are not here.** `page`, `media_type`, and `file_path` are in `std/http/static`, and reading CSV from a file is in `std/csv/table`.

## Costs
- No package is new. The calls of Linux are made with `libc`, in `files/tree/folder.rs`, `files/tree/inotify.rs`, `files/places.rs`, and `files/opened/opening.rs`, with a reason for each `unsafe`.
- The type of `FileError` has one field more, which a program that makes one has to write.
- The patterns for single names are written twice, in Asterion and in the runtime library, because a watch and a copy leave names out before they open anything. One list of cases tests both.
- A walk holds each folder on the way open, so it needs as many open files as the folders are deep.

## What we did not choose
- **Buffering as a mode** (`Buffered(Write)`), for the reason above.
- **Following links in a walk.** `info` says where one leads, and the program can walk there. What to do about a circle is its decision.
- **Files in memory that wait.** A handler cannot sleep, so a lock that is taken fails, and a watch ends when nothing changed. Both would otherwise be tests that never end.
- **Mapping files into memory, extended attributes, making pipes, the umask, changing the current folder, and names of users.** The last three are one for the whole process, or need what a static program does not have. No program needed the others.
