//! Publishers, which hand each value to the channels of their subscribers (EFF-48).

use std::collections::BTreeSet;
use std::mem;
use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_panics::failure;

use super::super::{Id, World, registry};
use super::channels::{self, Channel, SCOPE_ENDED, close, make};

/// A publisher.
pub(crate) struct Publisher {
    pub(super) scope: Id,
    /// The channels of its subscribers. Their numbers grow, so they are in the order in which they
    /// subscribed.
    pub(super) subscribers: BTreeSet<Id>,
}

/// Makes a publisher for a scope.
pub(crate) fn publisher(world: &mut World, scope: Id) -> Id {
    let id = registry::next();
    if registry::scope(scope).is_none() {
        failure::panic(SCOPE_ENDED);
    }
    world.publishers.insert(
        id,
        Publisher {
            scope,
            subscribers: BTreeSet::new(),
        },
    );
    id
}

/// A channel for a new subscriber of a publisher.
/// `None` if the scope of the publisher has ended (`SCOPE_ENDED`).
pub(crate) fn subscribe(world: &mut World, publisher: Id, capacity: u64) -> Option<Arc<Channel>> {
    let scope = world.publishers.get(&publisher)?.scope;
    registry::scope(scope)?;
    let channel = make(world, scope, capacity, Some(publisher));
    if let Some(found) = world.publishers.get_mut(&publisher) {
        found.subscribers.insert(channel.id);
    }
    Some(channel)
}

/// Hands a value to every subscriber, and closes the channel of one that has no room.
pub(crate) fn publish(world: &mut World, publisher: Id, value: u64, results: Results) {
    let mut subscribers = mem::take(&mut world.subscriber_ids);
    subscribers.clear();
    if let Some(found) = world.publishers.get(&publisher) {
        subscribers.extend(found.subscribers.iter().copied());
    }
    for channel in subscribers.drain(..) {
        let Some(found) = world.channels.get(&channel).cloned() else {
            continue;
        };
        let (sent, then) = found.try_send(value, results);
        then.finish_in(world);
        if !sent {
            close(world, &found);
        }
    }
    world.subscriber_ids = subscribers;
}

/// The number of subscribers whose channels are open.
pub(crate) fn subscribers(world: &World, publisher: Id) -> u64 {
    let count = world
        .publishers
        .get(&publisher)
        .map_or(0, |found| found.subscribers.len());
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The object of a publisher was freed, so nothing is published any more. The channels of its
/// subscribers are closed with their scope, as others are. Those that only the publisher referred to go now.
pub(crate) fn let_go_publisher(world: &mut World, publisher: Id) {
    let Some(gone) = world.publishers.remove(&publisher) else {
        return;
    };
    for channel in gone.subscribers {
        let is_left = world
            .channels
            .get(&channel)
            .is_some_and(|found| found.is_left());
        if is_left {
            channels::let_go(world, channel);
        }
    }
}
