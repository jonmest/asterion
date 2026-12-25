//! Writes a panic: its message, and then the calls that have not ended, the innermost first, each
//! with its place in the code of the program (MODE-42).
//!
//! The calls come from the frames on the stack (`frames`), and their places from the table that the
//! compiler put into the image (`asterion_abi::Lines`). A call without a place is one of the
//! standard library or of the runtime library, and is not listed. Nothing here runs before the
//! program panics, and nothing takes memory, because a signal handler panics too.

use std::fmt::{self, Write};
use std::iter;
use std::mem;
use std::ptr;
use std::slice;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, AtomicU8, AtomicUsize, Ordering};
use std::time::SystemTime;

use asterion_abi::{Lines, Place};
use asterion_runtime_fibers::frames::{self, Frame};
use asterion_runtime_values::text;

use crate::failure;
use crate::listing::{Line, Listing};
use crate::notes::{self, Level};

/// The table of the lines of the program, and the address that its addresses start at.
struct Table {
    lines: Lines<'static>,
    image: u64,
}

static TABLE: OnceLock<Table> = OnceLock::new();

/// How far the panic that ends the program is written. Only the first one is (EFF-35).
static WRITTEN: AtomicU8 = AtomicU8::new(NOT_YET);
const NOT_YET: u8 = 0;
const STARTED: u8 = 1;
const DONE: u8 = 2;

/// The message of the panic, as long as it is not written.
static UNWRITTEN: (AtomicPtr<u8>, AtomicUsize) =
    (AtomicPtr::new(ptr::null_mut()), AtomicUsize::new(0));

/// Which calls of a panic are written.
#[derive(Clone, Copy)]
pub(crate) enum From {
    /// None, for a panic that no code of the program caused.
    Nowhere,
    /// Those from this one on.
    Call(Frame),
    /// Those from this one on, whose number says only how large the stack is, because it is full.
    FullStack(Frame),
}

impl From {
    fn start(self) -> Option<Frame> {
        match self {
            From::Nowhere => None,
            From::Call(start) | From::FullStack(start) => Some(start),
        }
    }
}

/// Hands over the table of the lines of the program, whose image starts at the address `image`.
pub fn install(table: &'static [u8], image: u64) {
    if let Some(lines) = Lines::read(table) {
        TABLE.get_or_init(|| Table { lines, image });
    }
}

impl Table {
    /// The position of the place of a call, if it is in the code of the image.
    fn find(&self, after: u64) -> Option<u32> {
        let after = after.checked_sub(self.image)?;
        self.lines.before(u32::try_from(after).ok()?)
    }

    /// The first place that a panic lists, from this one outward.
    fn listed(&self, position: Option<u32>) -> Option<u32> {
        self.lines.outward(position, |place| place.is_listed)
    }

    /// The place that the function of a place was copied into.
    fn around(&self, position: u32) -> Option<u32> {
        self.listed(self.lines.place(position)?.inside)
    }

    /// The place of code that calls nothing of the program and cannot panic, if it is there that
    /// the program is, at the innermost of its calls. A panic never comes from it.
    fn unlisted(&self, calls: &[u64]) -> Option<u32> {
        let mut places = calls.iter().filter_map(|after| self.find(*after));
        let first = self
            .lines
            .outward(places.next(), |place| !place.file.is_empty());
        first.filter(|first| self.listed(Some(*first)) != Some(*first))
    }

    /// Calls `see` with the position of the place of each call from `start` on, until it gives back
    /// `false`.
    fn walk(&self, start: Frame, see: impl FnMut(u32) -> bool) {
        let calls = iter::successors(Some(start), |frame| frame.outer());
        self.each(calls.map(|frame| frame.after), see);
    }

    /// Calls `see` with the position of the place of each of the calls that come back to these
    /// addresses, until it gives back `false`.
    fn each(&self, calls: impl Iterator<Item = u64>, mut see: impl FnMut(u32) -> bool) {
        // A recursion comes back to the same address again and again: the last address, its place,
        // and the place around that.
        let mut last = (0, None, None);
        for after in calls {
            if after != last.0 {
                let place = self.listed(self.find(after));
                last = (after, place, place.and_then(|place| self.around(place)));
            }
            let (_, mut place, mut around) = last;
            while let Some(position) = place {
                if !see(position) {
                    return;
                }
                place = around;
                around = place.and_then(|place| self.around(place));
            }
        }
    }
}

/// Writes a panic with this message to `file`, after the text `before`: the message, and the calls
/// of `from`, and then the text `after`. If the program panicked before, only waits until that
/// panic is written.
pub(crate) fn write(file: i32, around: [&str; 2], message: &[u8], from: From) {
    let [before, after] = around;
    let style = Style::of(file);
    let after = if style == Style::Json {
        notes::END
    } else {
        after
    };
    if frames::is_walking() {
        // Going through the calls failed, and the signal of that came here.
        write_the_rest(file, style);
        failure::write_all(file, after.as_bytes());
        frames::stop_walking();
        WRITTEN.store(DONE, Ordering::Release);
        return;
    }
    if WRITTEN
        .compare_exchange(NOT_YET, STARTED, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        while WRITTEN.load(Ordering::Acquire) != DONE {
            // SAFETY: `poll` of no files only waits, for a millisecond.
            unsafe { libc::poll(ptr::null_mut(), 0, 1) };
        }
        return;
    }
    write_first(Output::new(file, style), before, message, from);
    failure::write_all(file, after.as_bytes());
    WRITTEN.store(DONE, Ordering::Release);
}

/// `write` for the first panic of the program.
fn write_first(mut output: Output, before: &str, message: &[u8], from: From) {
    output.begin();
    output.write_bytes(before.as_bytes());
    output.flush();
    UNWRITTEN.1.store(message.len(), Ordering::Relaxed);
    UNWRITTEN
        .0
        .store(message.as_ptr().cast_mut(), Ordering::Relaxed);
    let calls = TABLE.get().zip(from.start());
    let first = calls.and_then(|(table, start)| first_place(table, start));
    UNWRITTEN.0.store(ptr::null_mut(), Ordering::Relaxed);
    write_message(&mut output, message, first.as_ref()).ok();
    output.flush();
    let counts = if matches!(from, From::FullStack(_)) {
        Counts::Many
    } else {
        Counts::Exact
    };
    if let Some((table, start)) = calls {
        let mut listing = Listing::new();
        frames::walking(|| {
            table.walk(start, |position| {
                listing.add(position);
                true
            });
        });
        for line in listing.finish() {
            write_line(&mut output, table, &Counted { line, counts }).ok();
        }
        output.flush();
    }
}

/// The lines of a panic with the calls that come back to these addresses, the innermost first, each
/// after the end of the line before it.
#[must_use]
pub fn listed(calls: &[u64]) -> String {
    let first = TABLE.get().and_then(|table| table.unlisted(calls));
    lines_of(first, calls)
}

/// The same lines for a failure that the code raises that calls this: the calls from `start` on.
#[must_use]
pub fn listed_from(start: Frame) -> String {
    let calls = iter::successors(Some(start), |frame| frame.outer());
    let calls: Vec<u64> = frames::walking(|| calls.map(|frame| frame.after).collect());
    lines_of(None, &calls)
}

/// The message of a panic without a line at its end that says no more than the place of the first of
/// these calls, whose line says it as well.
#[must_use]
pub(crate) fn without_place<'message>(message: &'message str, calls: &str) -> &'message str {
    match message.rsplit_once('\n') {
        Some((before, place)) if calls.starts_with(&format!("\n{place} in ")) => before,
        Some(_) | None => message,
    }
}

/// The lines for the place `first`, if there is one, and for the calls after it.
fn lines_of(first: Option<u32>, calls: &[u64]) -> String {
    let mut text = String::new();
    let Some(table) = TABLE.get() else {
        return text;
    };
    let mut listing = Listing::new();
    if let Some(position) = first {
        listing.add(position);
    }
    table.each(calls.iter().copied(), |position| {
        listing.add(position);
        true
    });
    let counts = Counts::Exact;
    for line in listing.finish() {
        write_line(&mut text, table, &Counted { line, counts }).ok();
    }
    text
}

/// The place of the innermost call that has one.
fn first_place(table: &Table, start: Frame) -> Option<Place<'static>> {
    let mut first = None;
    frames::walking(|| {
        table.walk(start, |position| {
            first = Some(position);
            false
        });
    });
    first.and_then(|position| table.lines.place(position))
}

/// Writes the message, if it is not written, after going through the calls failed.
fn write_the_rest(file: i32, style: Style) {
    let message = UNWRITTEN.0.swap(ptr::null_mut(), Ordering::Relaxed);
    if message.is_null() {
        return;
    }
    let length = UNWRITTEN.1.load(Ordering::Relaxed);
    // SAFETY: `write` put the message there and runs still, so what it borrowed is alive.
    let message = unsafe { slice::from_raw_parts(message, length) };
    let mut output = Output::new(file, style);
    output.write_bytes(message);
    output.flush();
}

/// Writes the message of a panic. The line of it that says no more than the place of the first
/// call is left out, because the line of that call says it as well.
fn write_message(output: &mut Output, message: &[u8], first: Option<&Place<'_>>) -> fmt::Result {
    let lines = message.split(|byte| *byte == b'\n');
    for (position, line) in lines.enumerate() {
        if first.is_some_and(|first| is_place(line, first)) {
            continue;
        }
        if position > 0 {
            output.write_char('\n')?;
        }
        output.write_bytes(line);
    }
    Ok(())
}

/// Whether a line is that of a place and nothing else, such as `  src/main.ast:6`.
fn is_place(line: &[u8], place: &Place<'_>) -> bool {
    let number = line
        .strip_prefix(b"  ")
        .and_then(|line| line.strip_prefix(place.file.as_bytes()))
        .and_then(|line| line.strip_prefix(b":"));
    let number = number.and_then(|number| str::from_utf8(number).ok());
    number.and_then(|number| number.parse().ok()) == Some(place.line)
}

/// A line of the list, with how its calls are counted.
struct Counted {
    line: Line,
    counts: Counts,
}

/// Whether the numbers of calls are written.
#[derive(Clone, Copy)]
enum Counts {
    Exact,
    /// They only say how large the stack is, which differs between machines and runs.
    Many,
}

impl Counts {
    fn of(self, number: u64) -> Count {
        match self {
            Counts::Exact => Count::Exactly(number),
            Counts::Many => Count::Many,
        }
    }
}

/// How often calls are repeated or left out.
enum Count {
    Exactly(u64),
    Many,
}

impl fmt::Display for Count {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Count::Exactly(count) => write!(formatter, "{count}"),
            Count::Many => formatter.write_str("many"),
        }
    }
}

/// Writes a line of the list, after the end of the line before it.
fn write_line(output: &mut impl Write, table: &Table, counted: &Counted) -> fmt::Result {
    let Counted { line, counts } = *counted;
    match line {
        Line::Call(position) => {
            let Some(place) = table.lines.place(position) else {
                return Ok(());
            };
            let Place {
                function,
                file,
                line,
                ..
            } = place;
            write!(output, "\n  {file}:{line} in {function}")
        }
        Line::Again { calls: 1, times } => {
            let times = counts.of(times);
            write!(output, "\n  ... the same call {times} more times")
        }
        Line::Again { calls, times } => {
            let times = counts.of(times);
            write!(output, "\n  ... the same {calls} calls {times} more times")
        }
        Line::LeftOut(1) => write!(output, "\n  ... 1 more call"),
        Line::LeftOut(calls) => write!(output, "\n  ... {} more calls", counts.of(calls)),
    }
}

/// How a panic is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Plain,
    /// As an entry of a log.
    Json,
}

impl Style {
    /// That of the standard error is the one of the log of the program.
    fn of(file: i32) -> Style {
        if file == libc::STDERR_FILENO && notes::is_json() {
            Style::Json
        } else {
            Style::Plain
        }
    }
}

/// Text on its way to a file, in a fixed amount of memory.
struct Output {
    file: i32,
    style: Style,
    bytes: [u8; 1024],
    count: usize,
}

impl Output {
    fn new(file: i32, style: Style) -> Output {
        Output {
            file,
            style,
            bytes: [0; 1024],
            count: 0,
        }
    }

    /// Begins an entry, if the panic is one of a log.
    fn begin(&mut self) {
        if mem::replace(&mut self.style, Style::Plain) == Style::Json {
            notes::begin(self, Level::Error, SystemTime::now()).ok();
            self.flush();
            self.style = Style::Json;
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for part in bytes.chunks(self.bytes.len()) {
            if part.len() > self.bytes.len() - self.count {
                self.flush();
            }
            let end = self.count + part.len();
            if let Some(room) = self.bytes.get_mut(self.count..end) {
                room.copy_from_slice(part);
                self.count = end;
            }
        }
    }

    fn flush(&mut self) {
        let bytes = self.bytes.get(..self.count).unwrap_or_default();
        match self.style {
            Style::Plain => failure::write_all(self.file, bytes),
            Style::Json => text::escape_json(bytes, |part| failure::write_all(self.file, part)),
        }
        self.count = 0;
    }
}

impl Write for Output {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.write_bytes(text.as_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::Place;

    use super::{is_place, without_place};

    // [PRG-100], [MODE-42]
    #[test]
    fn a_message_loses_its_place_only_if_the_first_call_has_it() {
        let calls = "\n  main.ast:6 in share\n  main.ast:9 in main";
        assert_eq!(without_place("no\n  main.ast:6", calls), "no");
        assert_eq!(without_place("no\n  main.ast:7", calls), "no\n  main.ast:7");
        assert_eq!(without_place("no\nmore", calls), "no\nmore");
        assert_eq!(without_place("no", ""), "no");
    }

    // [MODE-42]
    #[test]
    fn only_a_line_with_the_place_alone_is_the_place() {
        let place = Place {
            function: "main",
            file: "src/main.ast",
            line: 6,
            is_listed: true,
            inside: None,
        };
        assert!(is_place(b"  src/main.ast:6", &place));
        assert!(!is_place(b"  src/main.ast:61", &place));
        assert!(!is_place(b"  src/main.ast:6: assert(a)", &place));
        assert!(!is_place(b"src/main.ast:6", &place));
    }
}
