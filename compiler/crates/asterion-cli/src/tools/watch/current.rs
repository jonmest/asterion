//! The program that `asterion dev` runs now, and how both end (CMD-08, PKG-30).
//!
//! Ctrl-C has to end both at any moment, also while the next program is built. So a thread of its
//! own waits for the signals. It ends the program, and then this `asterion` by the same signal.

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, getpgrp, getpid, getsid};
use rustix::termios::tcgetpgrp;
use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
use signal_hook::iterator::Signals;
use signal_hook::low_level;

use crate::disk;
use crate::tools::watch::kept::{Kept, Stopped};
use crate::tools::watch::loaded::Loaded;

/// How often a program is looked at that Ctrl-C has reached, and how many times before it is asked
/// once more: five seconds.
const LOOK: Duration = Duration::from_millis(10);
const LOOKS: u32 = 500;

/// How a program is started.
pub(crate) struct Start<'program> {
    pub(crate) arguments: &'program [String],
    /// More variables of its environment.
    pub(crate) variables: &'program [Setting<'program>],
    /// The folder that it runs in, if it is not the one of this `asterion`.
    pub(crate) folder: Option<&'program Path>,
    pub(crate) keyboard: Keyboard,
}

/// A variable of the environment, and its value.
pub(crate) struct Setting<'program> {
    pub(crate) name: &'program str,
    pub(crate) value: &'program OsStr,
}

/// Who reads the keyboard.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keyboard {
    Program,
    Nobody,
}

/// The place of the one program that runs. It is empty before the first start, and after the
/// program ended.
pub(crate) struct Current {
    shared: Arc<Shared>,
    /// What was started last. The system keeps it as long as this does.
    program: Option<Loaded>,
}

struct Shared {
    running: Mutex<Option<Running>>,
    /// Whether everything ends, so that nothing may start any more.
    is_ending: AtomicBool,
}

struct Running {
    kept: Kept,
    /// Whether it is in the process group of the terminal. Ctrl-C reaches it then by itself.
    hears_terminal: bool,
}

impl Current {
    /// Starts to wait for the signals that end this `asterion`. From now on, it ends only after
    /// the program.
    pub(crate) fn new() -> io::Result<Self> {
        let shared = Arc::new(Shared {
            running: Mutex::new(None),
            is_ending: AtomicBool::new(false),
        });
        let mut wanted = vec![SIGINT, SIGTERM, SIGQUIT];
        // `nohup` starts a program so that it goes on when the terminal is closed.
        if !is_ignored(SIGHUP) {
            wanted.push(SIGHUP);
        }
        let signals = Signals::new(wanted)?;
        let for_signals = Arc::clone(&shared);
        thread::Builder::new()
            .name("asterion-signals".to_owned())
            .spawn(move || wait_for_signals(signals, &for_signals))?;
        Ok(Self {
            shared,
            program: None,
        })
    }

    /// Starts `program`. The one before has ended, or was stopped.
    pub(crate) fn start(&mut self, program: Loaded, start: &Start<'_>) -> io::Result<()> {
        let group = match start.keyboard {
            Keyboard::Program => group_of_terminal(),
            Keyboard::Nobody => None,
        };
        let mut command = Kept::command(&program, group)?;
        let variables = start.variables.iter();
        command
            .args(start.arguments)
            .envs(variables.map(|variable| (variable.name, variable.value)));
        if let Some(folder) = start.folder {
            command.current_dir(folder);
        }
        let mut running = self.shared.running();
        if !self.shared.is_ending.load(Ordering::SeqCst) {
            *running = Some(Running {
                kept: Kept::start(command)?,
                hears_terminal: group.is_some(),
            });
        }
        self.program = Some(program);
        Ok(())
    }

    /// Whether a program runs, or ended without that `ended` was asked since.
    pub(crate) fn is_running(&self) -> bool {
        self.shared.running().is_some()
    }

    /// Whether the program that runs is this executable.
    pub(crate) fn is_same(&self, executable: &[u8]) -> bool {
        let program = self.program.as_ref();
        self.is_running() && program.is_some_and(|program| program.content() == executable)
    }

    /// The exit code of the program, once after it ended. A shell would give the same one.
    pub(crate) fn ended(&self) -> io::Result<Option<i32>> {
        let mut running = self.shared.running();
        let ended = running.as_mut().map(|running| running.kept.ended());
        let status = ended.transpose()?.flatten();
        if status.is_some() {
            *running = None;
        }
        // The keeper has always one, unless somebody ended it.
        Ok(status.map(|status| status.code().unwrap_or(1)))
    }

    /// Ends the program, if one runs, and waits until it is gone.
    pub(crate) fn stop(&self) -> io::Result<Stopped> {
        let mut running = self.shared.running();
        let running = running.take().map(|running| running.kept);
        running.map_or(Ok(Stopped::InTime), Kept::stop)
    }
}

impl Shared {
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The process group of this `asterion`, if it is the one that reads the keyboard of the terminal
/// on the standard input.
fn group_of_terminal() -> Option<Pid> {
    let group = tcgetpgrp(io::stdin()).ok()?;
    (group == getpgrp()).then_some(group)
}

/// Whether the one who started this `asterion` has it ignore a signal.
fn is_ignored(signal: i32) -> bool {
    let status = disk::read(Path::new("/proc/self/status")).unwrap_or_default();
    let status = String::from_utf8_lossy(&status);
    let ignored = status.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let ignored = ignored.and_then(|bits| u64::from_str_radix(bits.trim(), 16).ok());
    // The first bit is for the signal 1.
    ignored.is_some_and(|bits| (bits << 1 >> signal) & 1 == 1)
}

/// The first signal ends the program and then this `asterion`, and a second one this `asterion` at
/// once. The keeper then ends the program.
fn wait_for_signals(mut signals: Signals, shared: &Arc<Shared>) {
    for signal in signals.forever() {
        if signal == SIGQUIT && does_program_answer(shared) {
            continue;
        }
        let is_second = shared.is_ending.swap(true, Ordering::SeqCst);
        if is_second || signal == SIGQUIT {
            end_by(signal);
        }
        let for_end = Arc::clone(shared);
        let started = thread::Builder::new()
            .name("asterion-end".to_owned())
            .spawn(move || end(&for_end, signal));
        if started.is_err() {
            end_by(signal);
        }
    }
}

/// Whether `SIGQUIT` from the keyboard is for the program, which then says what its tasks do
/// (PRG-55).
fn does_program_answer(shared: &Shared) -> bool {
    let running = shared.running();
    running
        .as_ref()
        .is_some_and(|running| running.hears_terminal)
}

/// Ends the program, and then this `asterion` by `signal`.
fn end(shared: &Shared, signal: i32) {
    // This is held until the end, so nothing can happen to the program any more.
    let mut place = shared.running();
    if let Some(mut running) = place.take() {
        // A second signal would end the program before its `defer` expressions are done.
        if running.hears_terminal && is_for_group(signal) {
            wait(&mut running.kept);
        }
        drop(running.kept.stop());
    }
    end_by(signal);
}

/// Whether `signal` reached every process of the terminal's process group, and not only this one.
/// When a terminal is closed, the system tells the leader of its session. If that is a shell, it
/// tells the others.
fn is_for_group(signal: i32) -> bool {
    let is_leader = getsid(None).is_ok_and(|leader| leader == getpid());
    match signal {
        SIGINT => true,
        SIGHUP => !is_leader,
        _ => false,
    }
}

/// Waits for a while until the program has ended.
fn wait(kept: &mut Kept) {
    for _ in 0..LOOKS {
        if !matches!(kept.ended(), Ok(None)) {
            return;
        }
        thread::sleep(LOOK);
    }
}

/// Ends this `asterion` as if it had never waited for `signal`.
fn end_by(signal: i32) {
    drop(low_level::emulate_default_handler(signal));
}
