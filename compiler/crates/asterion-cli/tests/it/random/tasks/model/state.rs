//! The state of a program, and whose turn it is.

use std::collections::VecDeque;
use std::fmt::Write;
use std::mem;

use crate::random::tasks::making::{LIMIT_OF_ALL, PLACES, ROOM};
use crate::random::tasks::steps::{Block, Step, What};

pub(super) type TaskId = usize;
pub(super) type ScopeId = usize;

/// What a step does to its task.
pub(super) enum After {
    Next,
    Exits(Exit),
    Waits,
}

/// How code ends: with its value, a failure, or because its task was cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exit {
    Value,
    Failure,
    Cancelled,
}

/// What a task still has to do, from the inside out.
#[derive(Debug, Clone)]
pub(super) enum Frame {
    /// The steps of a block from this one on.
    Steps(Block, usize),
    /// Gives a place of a lock back, for the step with this name.
    Release(usize, usize),
    /// Runs deferred code.
    Defer(Block),
    /// The deferred code ends, and what ended before it goes on.
    Deferred(Exit),
    /// `attempt`, which keeps a failure. The one around deferred code has no name.
    Keep(Option<usize>),
}

/// What a task waits for, and which step it goes on with.
#[derive(Debug, Clone)]
pub(super) enum Waits {
    Timer(usize),
    Send(usize, usize),
    Receive(usize, usize),
    Lock(usize, usize, Block),
    Task(usize, TaskId),
    Scope(usize, ScopeId),
    /// For nothing, but the others get a turn.
    Turn,
}

#[derive(Debug, Clone)]
pub(super) enum State {
    Ready(Input),
    Runs,
    Waiting(Waits),
    Done(Exit),
}

/// What a task goes on with.
#[derive(Debug, Clone, Copy)]
pub(super) enum Input {
    Start,
    /// What it waited for came: whether it was sent, whether it was in time, or a value.
    Came(Waited),
    Ends(Exit),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Waited {
    Yes,
    No,
    Value(usize),
}

pub(super) struct Task {
    pub(super) scope: Option<ScopeId>,
    pub(super) frames: Vec<Frame>,
    pub(super) state: State,
    /// What it waited for last, while it is ready.
    pub(super) after: Option<Waits>,
    pub(super) cancel: Cancel,
    /// How much deferred code it runs, in which nothing cancels it (EXP-36).
    pub(super) deferred: usize,
    /// Whether it was cancelled in there, so that it stops where that ends (EFF-36).
    pub(super) stops_after: bool,
    /// A value from this channel that it got and has not looked at (EFF-23).
    pub(super) handed: Option<Handed>,
    /// The tasks of the group around its code.
    pub(super) group: Vec<TaskId>,
    /// The tasks of groups that its code is in, the outermost first.
    pub(super) inside: Vec<TaskId>,
    pub(super) waiters: Vec<TaskId>,
}

/// Whether a task was cancelled, and stops already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cancel {
    No,
    Asked,
    Stops,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Group,
    Limit(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Runs,
    /// Its tasks are cancelled.
    Stops,
    Over,
}

/// What the task that opened a scope learns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ending {
    Whole,
    Late,
    Failed,
}

pub(super) struct Scope {
    pub(super) parent: TaskId,
    pub(super) body: TaskId,
    pub(super) tasks: Vec<TaskId>,
    pub(super) kind: Kind,
    pub(super) phase: Phase,
    pub(super) ending: Ending,
    /// Whether a task of it waited. If none did, the code after the scope goes on at once.
    pub(super) has_waited: bool,
}

#[derive(Default)]
pub(super) struct Channel {
    pub(super) values: VecDeque<usize>,
    pub(super) receivers: Vec<TaskId>,
    pub(super) senders: Vec<Sender>,
    pub(super) is_closed: bool,
}

#[derive(Default)]
pub(super) struct Lock {
    pub(super) holders: Vec<TaskId>,
    pub(super) waiters: Vec<TaskId>,
}

/// What happens at a moment.
#[derive(Clone, Copy)]
pub(super) enum Timer {
    Wake(TaskId),
    Late(ScopeId),
}

/// When something happens.
pub(super) struct Alarm {
    pub(super) due: i64,
    pub(super) timer: Timer,
}

/// A task that waits to send a value.
pub(super) struct Sender {
    pub(super) task: TaskId,
    pub(super) value: usize,
}

/// A value that a channel gave to a task.
pub(super) struct Handed {
    pub(super) channel: usize,
    pub(super) value: usize,
}

#[derive(Default)]
pub(super) struct Model {
    pub(super) now: i64,
    /// In the order in which they were set.
    pub(super) timers: Vec<Alarm>,
    pub(super) ready: VecDeque<TaskId>,
    pub(super) tasks: Vec<Task>,
    pub(super) scopes: Vec<Scope>,
    pub(super) channels: Vec<Channel>,
    pub(super) locks: Vec<Lock>,
    pub(super) said: String,
}

/// What the program writes, or nothing if every task of it waits at some time and nothing can wake
/// one, which is a panic (EFF-43).
pub(in crate::random::tasks) fn run(program: &Block) -> Option<String> {
    let mut model = Model::default();
    model.channels.extend(ROOM.map(|_| Channel::default()));
    model.locks.extend(PLACES.map(|_| Lock::default()));
    let root = model.task(None);
    let body = Block::from(vec![Step {
        number: 0,
        what: What::Limit(LIMIT_OF_ALL, Block::clone(program)),
    }]);
    model.tasks[root].frames.push(Frame::Steps(body, 0));
    model.ready.push_back(root);
    loop {
        while let Some(task) = model.ready.pop_front() {
            model.go_on(task);
        }
        if matches!(model.tasks[root].state, State::Done(_)) {
            let is_free = model.locks.iter().all(|lock| lock.holders.is_empty());
            assert!(is_free, "a lock is not free at the end");
            return Some(model.said.trim_end().to_owned());
        }
        if !model.next_moment() {
            return None;
        }
    }
}

impl Model {
    pub(super) fn say(&mut self, id: usize, mark: &str) {
        write!(self.said, "{id}{mark} ").unwrap();
    }

    pub(super) fn task(&mut self, scope: Option<ScopeId>) -> TaskId {
        self.tasks.push(Task {
            scope,
            frames: Vec::new(),
            state: State::Ready(Input::Start),
            after: None,
            cancel: Cancel::No,
            deferred: 0,
            stops_after: false,
            handed: None,
            group: Vec::new(),
            inside: Vec::new(),
            waiters: Vec::new(),
        });
        self.tasks.len() - 1
    }

    /// The clock jumps to the next timer, and all that are due then fire in the order in which they
    /// were set.
    pub(super) fn next_moment(&mut self) -> bool {
        let Some(due) = self.timers.iter().map(|alarm| alarm.due).min() else {
            return false;
        };
        self.now = due;
        while let Some(at) = self.timers.iter().position(|alarm| alarm.due == due) {
            match self.timers.remove(at).timer {
                Timer::Wake(task) => self.wake(task, Waited::Yes),
                Timer::Late(scope) => {
                    self.scopes[scope].ending = Ending::Late;
                    self.scopes[scope].has_waited = true;
                    self.cancel_scope(scope);
                }
            }
        }
        true
    }

    pub(super) fn timer(&mut self, millis: i64, timer: Timer) {
        let due = self.now + millis;
        self.timers.push(Alarm { due, timer });
    }

    /// Whether the task stops at an operation of `Async` (EFF-36).
    pub(super) fn stops(&self, task: TaskId) -> bool {
        let task = &self.tasks[task];
        task.cancel == Cancel::Asked && task.deferred == 0
    }

    /// The task waits from now on.
    pub(super) fn wait(&mut self, task: TaskId, waits: Waits) {
        let is_scope = matches!(waits, Waits::Scope(..));
        self.tasks[task].state = State::Waiting(waits);
        if let Some(scope) = self.tasks[task].scope.filter(|_| !is_scope) {
            self.scopes[scope].has_waited = true;
        }
    }

    /// A task that waits joins the end of the line with what it waited for.
    pub(super) fn wake(&mut self, task: TaskId, came: Waited) {
        self.wake_with(task, Input::Came(came));
        self.ready.push_back(task);
    }

    pub(super) fn wake_with(&mut self, task: TaskId, input: Input) {
        let ready = State::Ready(input);
        if let State::Waiting(waits) = mem::replace(&mut self.tasks[task].state, ready) {
            self.tasks[task].after = Some(waits);
        }
    }

    /// A task that waits joins the end of the line, and stops there.
    pub(super) fn stop(&mut self, task: TaskId) {
        self.wake_with(task, Input::Ends(Exit::Cancelled));
        self.ready.push_back(task);
    }
}
