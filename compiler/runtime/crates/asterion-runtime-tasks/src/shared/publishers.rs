//! Publishers, which hand each value to the channels of their subscribers (EFF-48).

use std::collections::BTreeSet;
use std::sync::Arc;

use asterion_runtime_fibers::fibers::Results;
use asterion_runtime_panics::failure;

use super::super::{Id, World, registry};
use super::channels::{Channel, close, drop_channel, make};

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
    let Some(found) = registry::scope(scope) else {
        failure::panic("the scope has already ended")
    };
    found.details().publishers.push(id);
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
    let found = world.publishers.get(&publisher)?;
    let channel = make(world, found.scope, capacity, Some(publisher));
    if let Some(found) = world.publishers.get_mut(&publisher) {
        found.subscribers.insert(channel.id);
    }
    Some(channel)
}

/// Hands a value to every subscriber, and closes the channel of one that has no room.
pub(crate) fn publish(world: &mut World, publisher: Id, value: u64, results: Results) {
    let subscribers = world
        .publishers
        .get(&publisher)
        .map(|found| found.subscribers.clone())
        .unwrap_or_default();
    for channel in subscribers {
        let Some(found) = world.channels.get(&channel).cloned() else {
            continue;
        };
        let (sent, then) = found.try_send(value, results);
        then.finish_in(world);
        if !sent {
            close(world, &found);
        }
    }
}

/// The number of subscribers whose channels are open.
pub(crate) fn subscribers(world: &World, publisher: Id) -> u64 {
    let count = world
        .publishers
        .get(&publisher)
        .map_or(0, |found| found.subscribers.len());
    u64::try_from(count).unwrap_or(u64::MAX)
}

/// The scope of a publisher ended: the channels of its subscribers are dropped, and nothing can
/// subscribe any more.
pub(crate) fn drop_publisher(world: &mut World, publisher: Id) {
    let Some(found) = world.publishers.remove(&publisher) else {
        return;
    };
    for channel in found.subscribers {
        drop_channel(world, channel);
    }
}

/// The object of a publisher was freed. While its scope is open, the scope still ends it.
pub(crate) fn let_go_publisher(world: &mut World, publisher: Id) {
    let scope = world.publishers.get(&publisher).map(|found| found.scope);
    if scope.is_some_and(|scope| registry::scope(scope).is_none()) {
        world.publishers.remove(&publisher);
    }
}
