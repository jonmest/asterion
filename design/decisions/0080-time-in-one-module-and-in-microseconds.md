# 0080 — Time in One Module, and in Microseconds

**Date:** 2026-12-23

**Status:** Accepted. It replaces the modules and the names of decision 0046. Its reasons for the database of time zones and for patterns stay.

## Context
Time was in seven modules with four types of failure. A `Time` counted milliseconds, so one that came from Postgres was not the same when it went back, and `where changed_at = ${note.changed_at}` found no row. The library measured in seven places with a clock that somebody can set back.

## Microseconds
| | Smallest step | From 1970, each way | Room |
|---|---|---|---|
| JavaScript `Date`, and this library before | Millisecond | 292 million years (`Date`: 270,000) | 8 bytes |
| Postgres, Python, SQL | **Microsecond** | **292,277 years** | **8 bytes** |
| Go, Rust, Java, C#, `Temporal` | Nanosecond, C# 100 of them | From 292 years, in one number of 64 bits, to a billion, in two | 8 to 16 bytes |

One `i64` of microseconds is what the databases have that programs store times in, and it is as fast as before. Nanoseconds in one number end in the year 2262, and a birthday before 1678 or the end of a contract without one is a mistake then. In two numbers, a time is an object on both targets, and each comparison takes two. **What is lost** are the last three digits of the dates of files, of times from other services, and of the measurement of a single instruction: such a digit is dropped, as Postgres does.

- **The text of a `Time` always has six digits.** Java leaves out zeros at the end, and then `...04Z` sorts after `...04.5Z`. We write times as keys of tables in DynamoDB, where that is a row in the wrong place, once in a thousand times. A `TimeOfDay` has none, three, or six digits: these sort rightly without the `Z`, and the field of a form takes no more than three.
- **SQLite** has a text for a time. A whole second has no fraction there any more, because `current_timestamp` writes it like that: such a row is found again as well.
- **Timers count microseconds, too,** so a simulation adds two pauses of 600 microseconds to 1.2 milliseconds. A real pause still ends at a millisecond, and never too early.

## The clock for measuring
- **It counts from the start of the program** on both targets, so what a program writes at its end is how long it ran.
- **`Clock.elapsed()` gives a `Duration`,** and not a number of nanoseconds. A type of its own for a moment of this clock, as `Instant` in Rust, would keep people from comparing two programs, but it needs a name, a module, and functions, for the one line `Clock.elapsed() - start`.
- **It goes on while the machine sleeps** (`CLOCK_BOOTTIME`). Go and Rust use the one that stands still then. But a lock in Redis ends while a laptop is closed, and a program that wakes up has to know that. A limit of time around work can therefore be up when the machine wakes, which is right for what waits for others. Timers use the other clock, so they come later and never too early.
- **In a page, `performance.now()` counts on from `Date.now()`,** and what comes out is always in the millisecond that `Date.now()` says. So the clock has the exactness of the browser, and follows it if somebody sets it.

## One module
- **One import has everything,** and what one does stands behind the value: `time.to_local(zone)`, `date.format(pattern)`. The files inside follow from what needs what. Four functions go through the index, because the compiler looks for them there: `to_local`, `at`, `start_of_day`, and `offset_seconds`.
- **`DateTime` is `LocalDateTime`.** In most languages a "date time" is a moment, and two services in two zones that stored ours stored different things.
- **A `Time` has no `hour()`.** It was the hour in UTC, and nothing at the call said so.
- **Four tags,** `time"..."`, `date"..."`, `duration"..."`, and `pattern"..."`. The first one has the name of the module, so every import of `std/time` has it already. People call variables `time`, `date`, `duration`, and `pattern` as well, and so `date < date"2027-01-31"` was an error. A variable does not hide a tag any more (`[EXP-29]`): what stands directly before a text is almost never a variable.
- **The zone of the machine is in `Clock`,** because a page needs it most, and `Env` is only for native programs. Decision 0046 left it out because a service should not depend on it, which is still right.
- **The hour that is there twice, or not at all, has a parameter with a name,** `to_time(zone, at_change: Later)`, with the three choices that `Temporal` has. Its fourth, to refuse, is `to_times`, which gives all moments.
- **`to_http_date` and `parse_http_date` are functions and no pattern.** `format.http()` wrote `GMT` after the hour of whatever zone it got.
- **A year of two digits** is the one in which the day of the week is right. RFC 9110 says how to do it with the present time. Both give the same for every right date, and this one needs no clock.
- **`Zone.all()`** is what a page with a choice of zones needs, and only the target has the list.
- **`divided_by`** is there because the library itself divided the microseconds in two places. `/` would need two operands of one type.
- **What the first design did not have:** `try_times`, `try_from_unix_seconds`, and `try_from_unix_millis` for numbers from outside, because fewer of them fit now; `to_unix_seconds`, which nine places of the library calculated by hand, four of them wrongly before 1970; `first_of_week`, `quarter`, `first_of_quarter`, `on_or_after`, `on_or_before`, `Date.from_week`, `to_iso`.

## Ranges of days
`a..b` takes two dates (`[TYP-100]`). A function `days_until` would have given a list, and then someone wants it backwards, or each second one, which ranges have already. The trait of ranges stays inside of the library, so no other type gets one.

## The JSON of times
The module of JSON needed `std/time` for the JSON of a moment, so every program with JSON read all of `std/time`. Now `std/encoding/times` says how these types are written in every format (decision 0081), and a program gets this module if it has both `std/encoding` and `std/time` (`BETWEEN` in `asterion-spec`). Nobody can miss it: who has a `Time` has `std/time`, and who writes JSON has `std/encoding`. A program without tasks does not read `std/async` any more either.

| `asterion check` of a program with | Before | Now |
|---|---|---|
| one line | 138 ms | 118 ms |
| JSON | 187 ms | 152 ms |
| dates | 193 ms | 155 ms |
| JSON and dates | 170 ms | 179 ms |

## What we did not choose
- **A type for a moment with its zone,** and one for "2 months and 3 days": as in 0046, no program needed them.
- **Names in other languages.** Only a browser has them. A native program would need tables of several megabytes, and the choice of a form belongs to the design of the program.
- **A negative `Duration`.** Two moments in the wrong order give 0 with `since`, and a program that wants to know compares them.

## Reconsider if
- A program needs the last digits of a time from a file or another service.
- Somebody puts so many dates into a program that the order of texts without a `Z` gets confused with that of moments.
