//! Scopes and tasks: how they start, end, and are cancelled (EFF-21, EFF-35, EFF-36, EFF-46).

use std::mem;

use super::state::{
    Cancel, Ending, Exit, Frame, Handed, Input, Kind, Model, Phase, Scope, ScopeId, State, TaskId,
    Timer, Waited, Waits,
};
use crate::random::tasks::steps::Block;

impl Model {
    /// Starts a scope that `parent` waits for. The last block of `blocks` is its body, and the others
    /// are tasks.
    pub(super) fn scope(&mut self, parent: TaskId, name: usize, kind: Kind, blocks: &[Block]) {
        let Some((body, group)) = blocks.split_last() else {
            return;
        };
        let scope = self.scopes.len();
        let first = self.task_of(scope, body);
        self.scopes.push(Scope {
            parent,
            body: first,
            tasks: vec![first],
            kind,
            phase: Phase::Runs,
            ending: Ending::Whole,
            has_waited: false,
        });
        self.tasks[first].inside = self.tasks[parent].inside.clone();
        self.wait(parent, Waits::Scope(name, scope));
        if let Kind::Limit(millis) = kind {
            self.timer(millis, Timer::Late(scope));
            self.tasks[first].group = self.tasks[parent].group.clone();
        }
        for steps in group {
            let task = self.task_of(scope, steps);
            self.scopes[scope].tasks.push(task);
            self.tasks[first].group.push(task);
            self.tasks[task].inside = self.tasks[first].inside.clone();
            self.tasks[task].inside.push(task);
            self.ready.push_back(task);
        }
        // The body is the task that opened the scope, so it goes on at once.
        self.go_on(first);
    }

    /// A new task that runs a block.
    fn task_of(&mut self, scope: ScopeId, steps: &Block) -> TaskId {
        let task = self.task(Some(scope));
        let steps = Frame::Steps(Block::clone(steps), 0);
        self.tasks[task].frames.push(steps);
        task
    }

    /// A task ended: with it, perhaps, its scope, and the waiting of others for it.
    pub(super) fn end(&mut self, task: TaskId, exit: Exit) {
        self.tasks[task].state = State::Done(exit);
        let scope = self.tasks[task].scope;
        if let Some(scope) = scope {
            let found = &mut self.scopes[scope];
            found.tasks.retain(|other| *other != task);
            if task == found.body && exit == Exit::Value && !found.tasks.is_empty() {
                found.has_waited = true;
            }
            if exit == Exit::Failure {
                found.ending = Ending::Failed;
                self.cancel_scope(scope);
            }
        }
        for waiter in mem::take(&mut self.tasks[task].waiters) {
            // The body waits, which is cancelled before any of them if one fails.
            assert_eq!(
                exit,
                Exit::Value,
                "nobody waits for a task without a result"
            );
            self.wake(waiter, Waited::Yes);
        }
        if let Some(scope) = scope.filter(|scope| self.scopes[*scope].tasks.is_empty()) {
            self.end_scope(scope);
        }
    }

    fn end_scope(&mut self, scope: ScopeId) {
        if mem::replace(&mut self.scopes[scope].phase, Phase::Over) == Phase::Over {
            return;
        }
        self.no_limit(scope);
        let found = &self.scopes[scope];
        let (parent, has_waited) = (found.parent, found.has_waited);
        let input = match found.ending {
            _ if self.stops(parent) => Input::Ends(Exit::Cancelled),
            Ending::Failed => Input::Ends(Exit::Failure),
            Ending::Late => Input::Came(Waited::No),
            Ending::Whole => Input::Came(Waited::Yes),
        };
        self.wake_with(parent, input);
        if has_waited {
            self.ready.push_back(parent);
        } else {
            self.ready.push_front(parent);
        }
    }

    pub(super) fn cancel(&mut self, task: TaskId) {
        let found = &mut self.tasks[task];
        if matches!(found.state, State::Done(_)) || found.cancel == Cancel::Stops {
            return;
        }
        found.cancel = Cancel::Asked;
        if found.deferred > 0 {
            found.stops_after = true;
            return;
        }
        match found.state.clone() {
            State::Waiting(Waits::Scope(_, scope)) => self.cancel_scope(scope),
            State::Waiting(waits) => {
                self.leave(task, &waits);
                self.stop(task);
            }
            // It never began, so nothing of it runs.
            State::Ready(Input::Start) => {
                self.ready.retain(|other| *other != task);
                self.end(task, Exit::Cancelled);
            }
            State::Ready(_) => {
                if let Some(Handed { channel, value }) = found.handed.take() {
                    self.give_back(channel, value);
                }
                self.tasks[task].state = State::Ready(Input::Ends(Exit::Cancelled));
            }
            State::Runs | State::Done(_) => {}
        }
    }

    pub(super) fn cancel_scope(&mut self, scope: ScopeId) {
        if self.scopes[scope].phase != Phase::Runs {
            return;
        }
        self.scopes[scope].phase = Phase::Stops;
        self.no_limit(scope);
        for task in self.scopes[scope].tasks.clone() {
            self.cancel(task);
        }
    }

    fn no_limit(&mut self, scope: ScopeId) {
        self.timers
            .retain(|alarm| !matches!(alarm.timer, Timer::Late(of) if of == scope));
    }

    /// Takes a task out of the line of what it waits for.
    fn leave(&mut self, task: TaskId, waits: &Waits) {
        match waits {
            Waits::Timer(_) => {
                self.timers
                    .retain(|alarm| !matches!(alarm.timer, Timer::Wake(of) if of == task));
            }
            Waits::Send(_, channel) => {
                self.channels[*channel]
                    .senders
                    .retain(|sender| sender.task != task);
            }
            Waits::Receive(_, channel) => {
                self.channels[*channel].receivers.retain(|of| *of != task);
            }
            Waits::Lock(_, lock, _) => self.locks[*lock].waiters.retain(|of| *of != task),
            Waits::Task(_, other) => self.tasks[*other].waiters.retain(|of| *of != task),
            Waits::Scope(..) | Waits::Turn => {}
        }
    }
}
