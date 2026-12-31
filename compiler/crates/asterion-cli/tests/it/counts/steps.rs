//! Steps on a state in a record and on a record in an array (EXP-07): what is taken out only to be put back changed
//! stays where it is, and nothing around it is made anew. Needs the runtime library next to `asterion`: `just runtime`.

use crate::counts::waste;

const TYPES: &str = "type State = { items: Array[usize], count: usize, name: String }
type Outer = { state: State, other: usize }
type Maps = { counts: Map[usize, usize], count: usize }
type At = { x: usize }
fn row() -> State { State { items: [], count: 0, name: \"a\" } }";

/// How many bytes one more element of an array takes at most, for these numbers of rounds. A copy would take thousands.
const ELEMENT: u64 = 40;

/// Runs a step in a variable of its own and in one that a closure shares. Neither makes more in a round than this.
fn assert_step(name: &str, start: &str, step: &str, objects: u64, bytes: u64) {
    let own = format!(
        "  let mut {start}
  for n in 0..ROUNDS {{ {step} }}"
    );
    let shared = format!(
        "  let mut {start}
  let run = fn(n: usize) {{ {step} }}
  for n in 0..ROUNDS {{ run(n) }}"
    );
    for (kind, main) in [("own", own), ("shared", shared)] {
        let made = waste::each_round(&format!("step_{name}_{kind}"), TYPES, &main);
        assert!(
            made.objects <= objects && made.bytes <= bytes,
            "{name}, {kind}: {made:?}"
        );
    }
}

// [EXP-07], [ARC-11]
#[test]
fn a_step_on_a_field_makes_no_new_record() {
    let state = "state = row()";
    assert_step(
        "push",
        state,
        "state.items = state.items.push(n)",
        0,
        ELEMENT,
    );
    let more = "state = { ..state, items: state.items.push(n), count: state.count + 1 }";
    assert_step("more", state, more, 0, ELEMENT);
    let two = "state.items = state.items.push(n); state.count += 1";
    assert_step("two", state, two, 0, ELEMENT);
    let outer = "outer = Outer { state: row(), other: 1 }";
    let inside = "outer.state.items = outer.state.items.push(n)";
    assert_step("inside", outer, inside, 0, ELEMENT);
    let maps = "maps = Maps { counts: Map.new(), count: 0 }";
    let update = "maps.counts = maps.counts.update(n % 9, fn(old) old.unwrap_or(0) + 1)";
    assert_step("update", maps, update, 0, 0);
}
