//! Channels and locks (EFF-23, EFF-47).

use std::mem;

use super::state::{After, Frame, Handed, Model, Sender, TaskId, Waited, Waits};
use crate::random::tasks::making::{PLACES, ROOM};
use crate::random::tasks::steps::Block;

impl Model {
    pub(super) fn enter(&mut self, task: TaskId, id: usize, lock: usize, body: &Block) {
        self.say(id, "(");
        let frames = &mut self.tasks[task].frames;
        frames.push(Frame::Release(id, lock));
        frames.push(Frame::Steps(Block::clone(body), 0));
    }

    /// Gives the place of a task to the first one that waits for it (EFF-47).
    pub(super) fn release(&mut self, lock: usize, task: TaskId) {
        let place = self.locks[lock]
            .holders
            .iter()
            .position(|holder| *holder == task);
        let Some(place) = place else { return };
        self.locks[lock].holders.remove(place);
        while !self.locks[lock].waiters.is_empty() {
            let next = self.locks[lock].waiters.remove(0);
            if self.stops(next) {
                self.stop(next);
                continue;
            }
            self.locks[lock].holders.push(next);
            self.wake(next, Waited::Yes);
            return;
        }
    }

    pub(super) fn has_place(&self, lock: usize) -> bool {
        self.locks[lock].holders.len() < PLACES[lock]
    }

    /// Runs a block with a place that is free.
    pub(super) fn enter_new(&mut self, task: TaskId, id: usize, lock: usize, body: &Block) {
        self.locks[lock].holders.push(task);
        self.enter(task, id, lock, body);
    }

    pub(super) fn lock_or_wait(
        &mut self,
        task: TaskId,
        id: usize,
        lock: usize,
        body: Block,
    ) -> After {
        if self.has_place(lock) {
            self.enter_new(task, id, lock, &body);
            return After::Next;
        }
        self.locks[lock].waiters.push(task);
        self.waits(task, Waits::Lock(id, lock, body))
    }

    /// Puts a value into a channel. Nothing if there is no room.
    pub(super) fn send(&mut self, channel: usize, value: usize) -> Option<bool> {
        let found = &mut self.channels[channel];
        if found.is_closed {
            return Some(false);
        }
        if !found.receivers.is_empty() {
            self.give(channel, value);
            return Some(true);
        }
        (found.values.len() < ROOM[channel]).then(|| {
            found.values.push_back(value);
            true
        })
    }

    pub(super) fn send_or_wait(&mut self, task: TaskId, id: usize, channel: usize) -> After {
        if let Some(is_sent) = self.send(channel, id) {
            self.say(id, if is_sent { "s" } else { "x" });
            return After::Next;
        }
        self.channels[channel]
            .senders
            .push(Sender { task, value: id });
        self.waits(task, Waits::Send(id, channel))
    }

    /// Gives a value to the receiver that waits longest.
    fn give(&mut self, channel: usize, value: usize) {
        let receiver = self.channels[channel].receivers.remove(0);
        self.wake(receiver, Waited::Value(value));
        self.tasks[receiver].handed = Some(Handed { channel, value });
    }

    pub(super) fn give_back(&mut self, channel: usize, value: usize) {
        if self.channels[channel].receivers.is_empty() {
            self.channels[channel].values.push_front(value);
        } else {
            self.give(channel, value);
        }
    }

    /// Takes a value out of a channel, or `No` if it is over. Nothing if there is none yet.
    fn receive(&mut self, channel: usize) -> Option<Waited> {
        let found = &mut self.channels[channel];
        if let Some(value) = found.values.pop_front() {
            if !found.senders.is_empty() {
                let sender = found.senders.remove(0);
                found.values.push_back(sender.value);
                self.wake(sender.task, Waited::Yes);
            }
            return Some(Waited::Value(value));
        }
        found.is_closed.then_some(Waited::No)
    }

    pub(super) fn receive_or_wait(&mut self, task: TaskId, id: usize, channel: usize) -> After {
        if let Some(came) = self.receive(channel) {
            self.received(id, came);
            return After::Next;
        }
        self.channels[channel].receivers.push(task);
        self.waits(task, Waits::Receive(id, channel))
    }

    pub(super) fn close(&mut self, channel: usize) {
        let found = &mut self.channels[channel];
        found.is_closed = true;
        let receivers = mem::take(&mut found.receivers);
        let senders = mem::take(&mut found.senders);
        let senders = senders.into_iter().map(|sender| sender.task);
        for task in receivers.into_iter().chain(senders) {
            self.wake(task, Waited::No);
        }
    }
}
