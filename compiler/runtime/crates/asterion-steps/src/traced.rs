//! Runs a program under `ptrace`, and lets the processor stop after each instruction between its marks.

use std::ffi::{OsStr, OsString, c_int, c_long, c_void};
use std::io;
use std::mem;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::ptr;

/// What `ptrace` is asked for. The two C libraries of Linux have different types for it.
#[cfg(target_env = "musl")]
type Request = c_int;
#[cfg(not(target_env = "musl"))]
type Request = libc::c_uint;

/// What a line of the standard error begins with to be a mark.
const MARK: &[u8] = b"mark: ";

/// The mark after which nothing is counted.
const NOTHING: &str = "-";

/// The instructions between two marks.
pub(crate) struct Count {
    pub(crate) mark: String,
    pub(crate) steps: u64,
}

/// A part that is counted now.
struct Part {
    mark: String,
    thread: libc::pid_t,
    steps: u64,
    /// The address after the instruction that writes: each mark comes from there.
    after_write: u64,
}

/// Runs the program to its end, and gives the counts in their order.
pub(crate) fn run(
    program: &OsStr,
    arguments: impl Iterator<Item = OsString>,
) -> io::Result<Vec<Count>> {
    let mut command = Command::new(program);
    command.args(arguments).stderr(Stdio::null());
    // SAFETY: `PTRACE_TRACEME` only asks the parent to watch this process, and allocates nothing.
    unsafe { command.pre_exec(|| ask(libc::PTRACE_TRACEME, 0, 0, 0).map(drop)) };
    let child = command.spawn()?;
    let child = libc::pid_t::try_from(child.id()).map_err(io::Error::other)?;
    wait(child)?;
    let options = libc::PTRACE_O_TRACESYSGOOD | libc::PTRACE_O_TRACECLONE | libc::PTRACE_O_EXITKILL;
    ask(libc::PTRACE_SETOPTIONS, child, 0, options.into())?;
    go_on(child, libc::PTRACE_SYSCALL, 0)?;
    let mut tracer = Tracer {
        counts: Vec::new(),
        part: None,
    };
    loop {
        let stop = wait(-1)?;
        if libc::WIFEXITED(stop.status) || libc::WIFSIGNALED(stop.status) {
            if stop.thread == child {
                break;
            }
            continue;
        }
        tracer.stopped(stop)?;
    }
    Ok(tracer.counts)
}

struct Tracer {
    counts: Vec<Count>,
    part: Option<Part>,
}

impl Tracer {
    /// A thread stopped: after an instruction, at a call of the system, for a signal, or because it is new.
    fn stopped(&mut self, stop: Stop) -> io::Result<()> {
        let thread = stop.thread;
        let signal = libc::WSTOPSIG(stop.status);
        let is_event = stop.status >> 16 != 0;
        if signal == libc::SIGTRAP | 0x80 {
            // This is also the end of a call, which is no harm: a mark is only looked for while nothing is counted.
            if self.part.is_none() {
                self.mark(thread)?;
            }
        } else if signal == libc::SIGTRAP && !is_event {
            self.step(thread)?;
        } else if signal != libc::SIGTRAP && signal != libc::SIGSTOP {
            return go_on(thread, self.way_of(thread), signal);
        }
        go_on(thread, self.way_of(thread), 0)
    }

    /// How a thread goes on: by one instruction if it is counted, else to the next call of the system.
    fn way_of(&self, thread: libc::pid_t) -> Request {
        match &self.part {
            Some(part) if part.thread == thread => libc::PTRACE_SINGLESTEP,
            Some(_) => libc::PTRACE_CONT,
            None => libc::PTRACE_SYSCALL,
        }
    }

    fn step(&mut self, thread: libc::pid_t) -> io::Result<()> {
        let Some(part) = &mut self.part else {
            return Ok(());
        };
        part.steps += 1;
        let at = word_of(thread, mem::offset_of!(libc::user_regs_struct, rip))?;
        // The first step only ends the call that wrote the mark.
        if at == part.after_write && part.steps > 1 {
            self.mark(thread)?;
        }
        Ok(())
    }

    /// Begins a new part if the thread just writes a mark.
    fn mark(&mut self, thread: libc::pid_t) -> io::Result<()> {
        // SAFETY: a register set is only numbers, for which zero is valid.
        let mut registers: libc::user_regs_struct = unsafe { mem::zeroed() };
        let place = (&raw mut registers).cast::<c_void>();
        // SAFETY: `place` has the size that this request writes.
        let done = unsafe { libc::ptrace(libc::PTRACE_GETREGS, thread, 0, place) };
        if done == -1 {
            return Err(io::Error::last_os_error());
        }
        let is_write = if self.part.is_some() {
            // After the call, its number is gone, and the other registers are as they were.
            registers.rdi == 2
        } else {
            registers.orig_rax == 1 && registers.rdi == 2
        };
        if !is_write {
            return Ok(());
        }
        let text = text_at(thread, registers.rsi, registers.rdx)?;
        let Some(mark) = text.strip_prefix(MARK) else {
            return Ok(());
        };
        let mark = String::from_utf8_lossy(mark).trim_end().to_owned();
        let next = (mark != NOTHING).then_some(Part {
            mark,
            thread,
            steps: 0,
            after_write: registers.rip,
        });
        if let Some(Part { mark, steps, .. }) = mem::replace(&mut self.part, next) {
            self.counts.push(Count { mark, steps });
        }
        Ok(())
    }
}

/// At most this many bytes of a text are read: a mark is short.
const LONGEST: u64 = 200;

fn text_at(thread: libc::pid_t, start: u64, length: u64) -> io::Result<Vec<u8>> {
    let length = usize::try_from(length.min(LONGEST)).map_err(io::Error::other)?;
    let mut bytes = vec![0_u8; length];
    let own = libc::iovec {
        iov_base: bytes.as_mut_ptr().cast(),
        iov_len: length,
    };
    let start = usize::try_from(start).map_err(io::Error::other)?;
    let other = libc::iovec {
        iov_base: ptr::without_provenance_mut(start),
        iov_len: length,
    };
    // SAFETY: `own` is memory of this process, and the system checks the other one.
    let read = unsafe { libc::process_vm_readv(thread, &raw const own, 1, &raw const other, 1, 0) };
    let read = usize::try_from(read).map_err(|_| io::Error::last_os_error())?;
    bytes.truncate(read);
    Ok(bytes)
}

#[derive(Clone, Copy)]
struct Stop {
    thread: libc::pid_t,
    status: c_int,
}

fn wait(which: libc::pid_t) -> io::Result<Stop> {
    let mut status = 0;
    // SAFETY: `status` is a number of this function.
    let thread = unsafe { libc::waitpid(which, &raw mut status, libc::__WALL) };
    if thread == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(Stop { thread, status })
}

fn go_on(thread: libc::pid_t, way: Request, signal: c_int) -> io::Result<()> {
    match ask(way, thread, 0, signal.into()) {
        // The thread ended meanwhile.
        Err(problem) if problem.raw_os_error() == Some(libc::ESRCH) => Ok(()),
        done => done.map(drop),
    }
}

/// A word of the registers of a thread, at an offset in `user_regs_struct`.
fn word_of(thread: libc::pid_t, offset: usize) -> io::Result<u64> {
    let offset = c_long::try_from(offset).map_err(io::Error::other)?;
    ask(libc::PTRACE_PEEKUSER, thread, offset, 0).map(c_long::cast_unsigned)
}

/// A request without memory of this process. The system gives -1 for a failure. A word of -1 would be one too, which no
/// address of code is.
fn ask(request: Request, thread: libc::pid_t, address: c_long, data: c_long) -> io::Result<c_long> {
    // SAFETY: the requests above take numbers here, and no address of this process.
    let word = unsafe { libc::ptrace(request, thread, address, data) };
    if word == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(word)
}
