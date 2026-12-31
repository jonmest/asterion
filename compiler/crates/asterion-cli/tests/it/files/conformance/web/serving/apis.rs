//! APIs whose calls go to real servers.

use crate::files::conformance::same;

// [PRG-20], [PRG-24]
#[test]
fn a_feed_comes_as_it_is_told_and_a_service_that_is_away_costs_one_call() {
    let printed = same::printed_natively("native_feed", include_str!("../programs/feed.ast"));
    assert_eq!(printed, "tea cake\ntea cake\n503\n503\n");
}
