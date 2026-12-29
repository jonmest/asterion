//! A program that runs: how it ends, and that nothing of it stays behind.
//!
//! Its processes are one group, whose number is that of the first one. The thread that started it
//! waits for it, so the number stands for nothing else while a signal is sent to the group.

use std::collections::BTreeMap;
use std::io;
use std::mem;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child as Started, ExitStatus};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use asterion_runtime_panics::{failure, limit};
use tokio::sync::{oneshot, watch};
use tokio::time;

use super::command::{Command, Source};
use super::pipes::Pipes;
use super::problems::Problem;
use super::{start, terminal};
use crate::machine::leaving;
use crate::reactor;

/// How long programs that were asked to end have for it, before they are ended.
const GRACE: Duration = Duration::from_secs(5);

/// How long to wait until the system has cleared away processes that `SIGKILL` ended.
const AFTER_KILL: Duration = Duration::from_secs(1);

/// How often a signal handler tries to see which programs run, and how long it waits in between.
const TRIES: u32 = 50;
const BETWEEN_TRIES: Duration = Duration::from_millis(1);

/// The stack of the thread of a program. It only calls the system.
const STACK: usize = 256 * 1024;

/// How a program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exit {
    Code(i32),
    Signal(i32),
}

/// A program that runs, or has ended.
pub(super) struct Child {
    /// The number of its process group, while something of it may be there.
    group: Mutex<Option<libc::pid_t>>,
    asked: AtomicBool,
    exit: watch::Sender<Option<Exit>>,
    gone: watch::Sender<bool>,
}

/// The programs of which something may be there, by the number of their process group.
static RUNNING: Mutex<BTreeMap<libc::pid_t, Arc<Child>>> = Mutex::new(BTreeMap::new());

/// A program that was started, with its pipes.
pub(super) struct Launched {
    pub(super) guard: Guard,
    pub(super) pipes: Pipes,
}

/// Stops its program when it is dropped, unless the program was taken over.
pub(super) struct Guard(Option<Arc<Child>>);

impl Guard {
    /// Leaves it to the caller to stop the program.
    pub(super) fn take(mut self) -> Option<Arc<Child>> {
        self.0.take()
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(child) = &self.0 {
            child.end();
        }
    }
}

/// What tells whether a program was started.
pub(super) type Answer = oneshot::Receiver<Result<Launched, Problem>>;

/// Starts a program on a thread that stays until nothing of the program is left.
pub(super) fn launch(command: Command) -> (Arc<Child>, Answer) {
    failure::at_end(end_all);
    limit::at_once(end_all_from_signal);
    let child = Arc::new(Child {
        group: Mutex::new(None),
        asked: AtomicBool::new(false),
        exit: watch::Sender::new(None),
        gone: watch::Sender::new(false),
    });
    let (sender, answer) = oneshot::channel();
    let own = Arc::clone(&child);
    let thread = thread::Builder::new()
        .name("asterion-process".to_owned())
        .stack_size(STACK)
        .spawn(move || own.live(command, sender));
    if thread.is_err() {
        // The answer never comes, which `launched` finds.
        child.gone.send_replace(true);
    }
    (child, answer)
}

/// Waits until a program was started.
pub(super) async fn launched(answer: Answer) -> Result<Launched, Problem> {
    let no_thread = || Problem::Other("the system has no room for another thread".to_owned());
    answer.await.unwrap_or_else(|_| Err(no_thread()))
}

impl Child {
    /// The life of a program, on a thread of its own.
    fn live(
        self: &Arc<Self>,
        command: Command,
        sender: oneshot::Sender<Result<Launched, Problem>>,
    ) {
        let has_terminal = matches!(command.input, Source::Terminal);
        let modes = has_terminal.then(terminal::Modes::now).flatten();
        match start::start(command) {
            Ok(started) => {
                self.follow(started, sender);
                if let Some(modes) = modes {
                    modes.give_back(*self.exit.borrow());
                }
            }
            Err(problem) => drop(sender.send(Err(problem))),
        }
        self.gone.send_replace(true);
    }

    /// Hands over a program that was started, and waits until nothing of it is left.
    fn follow(
        self: &Arc<Self>,
        mut started: Started,
        sender: oneshot::Sender<Result<Launched, Problem>>,
    ) {
        let group = libc::pid_t::try_from(started.id()).unwrap_or(libc::pid_t::MAX);
        *self.group.lock().unwrap_or_else(PoisonError::into_inner) = Some(group);
        running(|all| all.insert(group, Arc::clone(self)));
        let pipes = Pipes::of(&mut started);
        // If the task that waits for the answer was cancelled, this drops the program and stops it.
        drop(sender.send(Ok(Launched {
            guard: Guard(Some(Arc::clone(self))),
            pipes,
        })));
        wait_until_ended(group);
        // The number of the group is still taken, because nobody has asked how the program ended.
        send(group, libc::SIGTERM);
        let exit = started.wait().map_or(Exit::Code(-1), exit_of);
        self.exit.send_replace(Some(exit));
        clear(group);
        running(|all| all.remove(&group));
        *self.group.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Sends a signal to everything of the program that is there.
    pub(super) fn signal(&self, signal: libc::c_int) {
        let group = self.group.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(group) = *group {
            send(group, signal);
        }
    }

    /// Asks the program to end, and ends it if it does not. Returns at once.
    pub(super) fn end(self: &Arc<Self>) {
        if self.is_gone() || self.asked.swap(true, Ordering::Relaxed) {
            return;
        }
        self.signal(libc::SIGTERM);
        let child = Arc::clone(self);
        drop(reactor::tokio().spawn(async move {
            if time::timeout(GRACE, child.gone()).await.is_err() {
                child.signal(libc::SIGKILL);
            }
        }));
    }

    /// Waits until the program itself has ended.
    pub(super) async fn exit(&self) -> Exit {
        let mut exit = self.exit.subscribe();
        let ended = exit.wait_for(Option::is_some).await;
        ended.ok().and_then(|exit| *exit).unwrap_or(Exit::Code(-1))
    }

    /// Waits until nothing of the program is left.
    pub(super) async fn gone(&self) {
        self.gone.subscribe().wait_for(|gone| *gone).await.ok();
    }

    fn is_gone(&self) -> bool {
        *self.gone.borrow()
    }
}

/// Stops every program and waits until nothing of them is left, because this program ends.
fn end_all() {
    for (signal, limit) in [(libc::SIGTERM, GRACE), (libc::SIGKILL, AFTER_KILL)] {
        let left: Vec<_> = running(|all| all.values().cloned().collect());
        for child in &left {
            child.signal(signal);
        }
        if leaving::until(limit, || left.iter().all(|child| child.is_gone())) {
            return;
        }
    }
}

/// Ends every program without waiting for any, because this program ends at once.
pub fn end_all_now() {
    let left: Vec<_> = running(|all| all.values().cloned().collect());
    for child in left {
        child.signal(libc::SIGKILL);
    }
}

/// The same in a signal handler, where the program ends after a panic (EFF-35). The thread that it interrupted may hold a lock, so
/// it waits for none of them for long.
fn end_all_from_signal() {
    for _ in 0..TRIES {
        if let Ok(all) = RUNNING.try_lock() {
            for child in all.values() {
                if let Ok(group) = child.group.try_lock()
                    && let Some(group) = *group
                {
                    send(group, libc::SIGKILL);
                }
            }
            return;
        }
        thread::sleep(BETWEEN_TRIES);
    }
}

fn running<T>(change: impl FnOnce(&mut BTreeMap<libc::pid_t, Arc<Child>>) -> T) -> T {
    change(&mut RUNNING.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Waits until the first process of a group has ended, and leaves its end to be asked for. One that
/// has the terminal can be stopped with Ctrl-Z, and goes on at once: nobody else could wake it.
fn wait_until_ended(group: libc::pid_t) {
    let id = libc::id_t::try_from(group).unwrap_or_default();
    loop {
        // SAFETY: an all-zero `siginfo_t` is a valid value.
        let mut info: libc::siginfo_t = unsafe { mem::zeroed() };
        let flags = libc::WEXITED | libc::WSTOPPED | libc::WNOWAIT;
        // SAFETY: `info` is valid for `waitid` to write.
        let waited = unsafe { libc::waitid(libc::P_PID, id, &raw mut info, flags) };
        if waited == 0 && info.si_code == libc::CLD_STOPPED {
            let flags = libc::WSTOPPED | libc::WNOHANG;
            // SAFETY: `info` is valid for `waitid` to write.
            unsafe { libc::waitid(libc::P_PID, id, &raw mut info, flags) };
            send(group, libc::SIGCONT);
            continue;
        }
        if waited == 0 || !is_error(libc::EINTR) {
            return;
        }
    }
}

/// Ends what a program left running, after it was asked to end and the program itself is gone.
fn clear(group: libc::pid_t) {
    if leaving::until(GRACE, || is_empty(group)) {
        return;
    }
    send(group, libc::SIGKILL);
    leaving::until(AFTER_KILL, || is_empty(group));
}

/// Whether no process of a group is left.
fn is_empty(group: libc::pid_t) -> bool {
    // A program that runs as the first of its machine, as in a container, gets the processes that
    // lost theirs, and they are there until it asks how they ended.
    // SAFETY: a null pointer means that the status is not wanted.
    while unsafe { libc::waitpid(-group, ptr::null_mut(), libc::WNOHANG) } > 0 {}
    // SAFETY: signal 0 is not sent, and only says whether there is someone to send it to.
    let found = unsafe { libc::kill(-group, 0) };
    found != 0 && is_error(libc::ESRCH)
}

fn is_error(code: i32) -> bool {
    io::Error::last_os_error().raw_os_error() == Some(code)
}

/// Sends a signal to a process group. One that is not there any more needs none.
fn send(group: libc::pid_t, signal: libc::c_int) {
    // SAFETY: `kill` has no conditions. The group is one that this program started.
    unsafe { libc::kill(-group, signal) };
}

fn exit_of(status: ExitStatus) -> Exit {
    match (status.code(), status.signal()) {
        (Some(code), _) => Exit::Code(code),
        (None, Some(signal)) => Exit::Signal(signal),
        (None, None) => Exit::Code(-1),
    }
}
