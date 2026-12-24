//! What a task does until it waits or ends.

use super::state::{
    After, Cancel, Exit, Frame, Input, Kind, Model, State, TaskId, Timer, Waited, Waits,
};
use crate::random::tasks::steps::{Step, What};

impl Model {
    /// Runs a task until it waits or ends.
    pub(super) fn go_on(&mut self, task: TaskId) {
        let State::Ready(input) = self.tasks[task].state.clone() else {
            return;
        };
        self.tasks[task].state = State::Runs;
        self.tasks[task].handed = None;
        let after = self.tasks[task].after.take();
        let mut exit = match input {
            Input::Start => None,
            Input::Ends(exit) => {
                self.unwinds(task, exit);
                // It got a place, and was cancelled before it could go on with it.
                if let Some(Waits::Lock(_, lock, _)) = after {
                    self.release(lock, task);
                }
                Some(exit)
            }
            Input::Came(came) => {
                self.came(task, after, came);
                None
            }
        };
        loop {
            exit = match exit {
                None => match self.step(task) {
                    After::Next => None,
                    After::Exits(exit) => Some(exit),
                    After::Waits => return,
                },
                Some(exit) => {
                    if self.tasks[task].frames.is_empty() {
                        self.end(task, exit);
                        return;
                    }
                    self.leave_frame(task, exit)
                }
            };
        }
    }

    /// Notes whether a task stops now. In deferred code, a failure can come after that.
    fn unwinds(&mut self, task: TaskId, exit: Exit) {
        let task = &mut self.tasks[task];
        task.cancel = match (exit, task.cancel) {
            (Exit::Cancelled, _) => Cancel::Stops,
            (Exit::Value | Exit::Failure, Cancel::Stops) => Cancel::Asked,
            (Exit::Value | Exit::Failure, before) => before,
        };
    }

    /// What a task waited for came.
    fn came(&mut self, task: TaskId, after: Option<Waits>, came: Waited) {
        match after {
            Some(Waits::Timer(id)) => self.say(id, &format!("@{}", self.now)),
            Some(Waits::Send(id, _)) => {
                self.say(
                    id,
                    if matches!(came, Waited::Yes) {
                        "s"
                    } else {
                        "x"
                    },
                );
            }
            Some(Waits::Receive(id, _)) => self.received(id, came),
            Some(Waits::Lock(id, lock, body)) => self.enter(task, id, lock, &body),
            Some(Waits::Scope(id, scope)) => {
                let mark = match (self.scopes[scope].kind, came) {
                    (Kind::Group, _) => "g",
                    (Kind::Limit(_), Waited::No) => "o",
                    (Kind::Limit(_), Waited::Yes | Waited::Value(_)) => "y",
                };
                self.say(id, mark);
            }
            Some(Waits::Task(id, _)) => self.say(id, "w"),
            Some(Waits::Turn) | None => {}
        }
    }

    pub(super) fn received(&mut self, id: usize, came: Waited) {
        match came {
            Waited::Value(value) => self.say(id, &format!("={value}")),
            Waited::Yes | Waited::No => self.say(id, "-"),
        }
    }

    /// Leaves the innermost block of a task. Gives back how the one around it ends, or nothing if the
    /// task goes on there.
    fn leave_frame(&mut self, task: TaskId, exit: Exit) -> Option<Exit> {
        let frame = self.tasks[task].frames.pop().unwrap();
        match frame {
            Frame::Steps(..) => Some(exit),
            Frame::Release(id, lock) => {
                if exit == Exit::Value {
                    self.say(id, ")");
                }
                self.release(lock, task);
                (exit != Exit::Value).then_some(exit)
            }
            Frame::Defer(cleanup) => {
                let task = &mut self.tasks[task];
                task.deferred += 1;
                task.frames.push(Frame::Deferred(exit));
                task.frames.push(Frame::Keep(None));
                task.frames.push(Frame::Steps(cleanup, 0));
                None
            }
            Frame::Deferred(before) => {
                self.tasks[task].deferred -= 1;
                if self.stops(task) && self.tasks[task].stops_after {
                    self.tasks[task].cancel = Cancel::Stops;
                    return Some(Exit::Cancelled);
                }
                (before != Exit::Value).then_some(before)
            }
            Frame::Keep(id) => {
                if exit == Exit::Cancelled {
                    return Some(exit);
                }
                if let Some(id) = id {
                    self.say(id, if exit == Exit::Value { "k" } else { "e" });
                }
                None
            }
        }
    }

    /// Does the next step of a task.
    fn step(&mut self, task: TaskId) -> After {
        let Some(Frame::Steps(block, at)) = self.tasks[task].frames.last_mut() else {
            return After::Exits(Exit::Value);
        };
        let Some(Step { number, what }) = block.get(*at).cloned() else {
            self.tasks[task].frames.pop();
            return After::Exits(Exit::Value);
        };
        *at += 1;
        let is_waiting = !matches!(
            what,
            What::Say
                | What::Fail
                | What::Close(_)
                | What::SendNow(_)
                | What::Guarded(..)
                | What::Attempt(_)
                | What::Cancel(_)
                | What::Stop(_)
        );
        if is_waiting && self.stops(task) {
            self.tasks[task].cancel = Cancel::Stops;
            return After::Exits(Exit::Cancelled);
        }
        self.do_step(task, number, what)
    }

    fn do_step(&mut self, task: TaskId, id: usize, what: What) -> After {
        match what {
            What::Say => self.say(id, ""),
            What::Fail => return After::Exits(Exit::Failure),
            What::Sleep(millis) => {
                self.timer(millis, Timer::Wake(task));
                return self.waits(task, Waits::Timer(id));
            }
            What::Send(channel) => return self.send_or_wait(task, id, channel),
            What::SendNow(channel) => {
                let is_sent = self.send(channel, id) == Some(true);
                self.say(id, if is_sent { "t" } else { "f" });
            }
            What::Receive(channel) => return self.receive_or_wait(task, id, channel),
            What::Close(channel) => {
                self.say(id, "c");
                self.close(channel);
            }
            What::Locked(lock, body) => return self.lock_or_wait(task, id, lock, body),
            What::LockedNow(lock, body) => {
                if self.has_place(lock) {
                    self.enter_new(task, id, lock, &body);
                } else {
                    self.say(id, "n");
                }
            }
            What::Limit(millis, body) => {
                self.scope(task, id, Kind::Limit(millis), &[body]);
                return After::Waits;
            }
            What::Group(blocks) => {
                self.scope(task, id, Kind::Group, &blocks);
                return After::Waits;
            }
            What::Guarded(cleanup, body) => {
                let frames = &mut self.tasks[task].frames;
                frames.extend([Frame::Defer(cleanup), Frame::Steps(body, 0)]);
            }
            What::Attempt(body) => {
                let frames = &mut self.tasks[task].frames;
                frames.extend([Frame::Keep(Some(id)), Frame::Steps(body, 0)]);
            }
            What::Cancel(position) => {
                self.say(id, "a");
                self.cancel(self.tasks[task].group[position]);
            }
            What::Stop(position) => {
                self.say(id, "a");
                self.cancel(self.tasks[task].inside[position]);
            }
            What::Wait(position) => {
                return self.wait_for(task, id, self.tasks[task].group[position]);
            }
            What::Check => {
                let waits = self.waits(task, Waits::Turn);
                self.wake(task, Waited::Yes);
                return waits;
            }
        }
        After::Next
    }

    pub(super) fn waits(&mut self, task: TaskId, waits: Waits) -> After {
        self.wait(task, waits);
        After::Waits
    }

    fn wait_for(&mut self, task: TaskId, id: usize, other: TaskId) -> After {
        match self.tasks[other].state {
            State::Done(Exit::Value) => {
                self.say(id, "w");
                After::Next
            }
            State::Done(_) => {
                self.tasks[task].cancel = Cancel::Stops;
                After::Exits(Exit::Cancelled)
            }
            State::Ready(_) | State::Runs | State::Waiting(_) => {
                self.tasks[other].waiters.push(task);
                self.waits(task, Waits::Task(id, other))
            }
        }
    }
}
