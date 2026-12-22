# 0046 — Dates, Time Zones, and Patterns

**Date:** 2026-12-22

**Status:** Accepted.

## Context
`std/clock` had moments in UTC. An invoice is due on a day, a shop opens at nine on its own clocks, and people read `22 December 2026`: none of these could be written without own code for calendars.

## Choice
- **Three modules next to `std/clock`**, which only got new functions: `std/date`, `std/zone` (`[PRG-58]`), and `std/format` (`[PRG-59]`). `year(time)` and `year(date)` cannot be in one module, and a program that needs only dates does not load the rest.
- **Everything is written in Asterion, except two functions**: whether the database of time zones has a name, and how far a zone is ahead of UTC at a moment. What the clocks show, the hour that is missing, and the start of a day follow from these two, so every target does the same.
- **The database is part of the native program**, from the crate `jiff-tzdb` `=1.0.0` (Unlicense OR MIT). It holds the files of the IANA (2026f) and depends on nothing. `asterion-runtime-io` reads them with about 150 lines of its own. A container image made from nothing has no `/usr/share/zoneinfo`, and a program that takes the file of the system where there is one gives different answers on different machines.
- **A page uses the database of its browser** through `Intl`, because ours would be more than most pages.
- **`times` gives all moments, and `time` takes a default.** An array of none, one, or two says everything, so there is no setting with names for the cases. The default is the one of Java and of `Temporal` in JavaScript.
- **A pattern is a template with a tag.** Its parts are variants of a type, so the compiler checks them without knowing anything about dates. In letters such as `yyyy-MM-dd`, `MM` and `mm` are confused, and only a run finds it.
- **Postgres:** `date`, `time`, and `timestamp` are read as `Date`, `TimeOfDay`, and `DateTime`. A `String` can still be sent to them.

## Costs
- One package from outside is new in the runtime library: 164 instead of 163 (`compiler/ratchet.toml`).
- Every native program is about 254,000 bytes larger, whether it uses a zone or not: the smallest start program has 3,089,968 bytes instead of 2,836,016. A start program with and without the database for each of the three would be six.
- A country that changes its clocks needs a new version of the crate, a new `asterion`, and a new build of the program.
- Before 1970, the database keeps one history for zones that agree since then: Stockholm has the one of Berlin.
- Two browsers can know different versions of the database.

## What we did not choose
- **`jiff` or `chrono-tz`.** We need one of their functions, and both bring a whole library for dates with it.
- **The files of the system first, and the packed ones if they are missing.** It would follow new rules without a build, but the same program would then do different things on two machines.
- **A type for a moment with its zone.** The functions take both. No program that we wrote needed them as one value.
- **The zone that the system or the browser is set to.** A service should not depend on it. A page may want it, and can ask with foreign code; it would be an operation of an effect.
- **Names in other languages.**

## Reconsider if
- Programs run for years without a build in countries that change their clocks at short notice.
- A page needs the zone of its reader often.
