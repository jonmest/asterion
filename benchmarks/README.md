# How Fast Programs Are

The same programs in Asterion, Rust, Go, and Node, and a command that measures them. It is the yardstick for work on the speed of the compiler, the runtime library, and the standard library (decision 0107). No test and no check depends on a time.

| Command | Use |
|---|---|
| `just bench` | Everything but `services` and `held-back`, in about five minutes |
| `just bench basics`, `just bench sieve trees` | One group, or some programs |
| `just bench services` | The web services. Needs Docker and `wrk`. For Node with a database, first `npm install --prefix benchmarks` |
| `just bench held-back` | The programs that nobody looks at (below) |
| `just bench --keep` | Also writes the numbers into `results.json`, with which later runs are compared |
| `just bench --tiny` | Only compares what the languages give, after a program was changed |

It needs Go, Node, and Python 3, and takes OCaml 5.4 for the group `effects` if it is there.

## The groups
| Group | What it is about | Where the ideas are from |
|---|---|---|
| `basics` | What every program does all the time | Our own |
| `numbers` | Loops, arrays, and calculations | Benchmarks Game, Are We Fast Yet |
| `data` | Trees, a cache, words, small tasks | Benchmarks Game, Richards |
| `clean` | Code as people like to read it, and the same by hand | Our own, and the measurements of Koka |
| `effects` | Handlers | effect-handlers-bench |
| `text`, `tasks` | Formats, and work at the same time | kostya/benchmarks, and our own |
| `real` | Two whole programs, after `examples/app_registry` and `examples/log_report` | Our own |
| `sweep` | Every function of the basic types, and patterns of every day, with 4,000 and with 64,000 items | Our own |
| `around` | Starting, sizes, checking, and building | Our own |
| `services` | A web service with Postgres | The six kinds of requests of TechEmpower |

All code is our own, and only ideas were taken. A folder has the program in each language, and the comment in `ours.ast` says what it does. `programs.txt` lists them with their sizes; a new one in Rust also stands in `Cargo.toml`.

## What is fair
- The same algorithm and the same result, which the command compares. Where a language has a usual way of its own, such as `Map` of Node for a cache, that way counts.
- Code as a good programmer of the language writes it, with its standard library, and the usual library where there is none. No `unsafe`, and no vector instructions by hand.
- Optimized builds, as people ship them.
- Ours are written for people to read. **No program is changed only to look better, and one that shows us badly stays.** That holds for warnings of the compiler too: `bodies` and `scheduler` have one that says why they are slow.
- A clause of ours resumes at most once. So `board` and `triples` choose with loops, and give up with an effect.
- Programs for one core get one, also with the garbage collectors of Go and Node, which would like a second.

## How it measures
Each program does its work again and again for 0.2 seconds, three times, in turns with the other languages, on the core that is most quiet. The first third of the rounds does not count, so that Node has compiled its code. A table has the best round, the middle one, and how many times slower we are than each other language at our best. `~` marks numbers whose middle is more than a tenth above the best, and the last line says if the machine was busy.

`objects` is how many objects our program made in one round and before it, as `ASTERION_CHECK_OBJECTS=1` counts them. It is nearly the same on every machine, so a change of it is never noise. A limit for it could stand in `compiler/ratchet.toml` one day. Counts of instructions need `perf`, which most systems allow only after `sudo sysctl kernel.perf_event_paranoid=2`. Then `perf stat -e instructions:u compiler/target/bench/ours/basics/calls/dist/main 32 0` counts one round.

In `services`, four threads of the processor are for the service, two for `wrk`, and two for Postgres. The services take turns twice, and the better turn counts.

`sweep` lists only what grows faster than its size, and what takes more than three times as long as in Go. A test fails if a public function of these modules has no case.

## The programs that are held back
Whoever works on the speed of the compiler, the runtime library, or the standard library **does not read and does not run the programs in `held-back/`**. They are ordinary programs by somebody who does not think of speed, in Asterion and Go. When a piece of that work is done, somebody else runs them. If they gained as well, the work was good for all programs, and not only for those that everybody looked at.

## Keeping numbers
A run says what became slower or faster than in `results.json`. It takes out how much slower or faster the other languages became, whose programs are the same: so a busy machine, or another one, changes little. What the services did is compared as it is.

`--keep` belongs to a quiet machine and to a commit without changes. `results.json` has for each group the commit, the versions, and the kind of machine, without names. The last run is always in `compiler/target/bench/last.json`.
