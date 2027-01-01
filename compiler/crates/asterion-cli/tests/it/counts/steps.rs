//! Steps on a state in a record and on a record in an array (EXP-07): what is taken out only to be put back changed
//! stays where it is, and nothing around it is made anew. Needs the runtime library next to `asterion`: `just runtime`.

use crate::counts::waste;

const TYPES: &str = "type State = { items: Array[usize], count: usize, name: String }
type Outer = { state: State, other: usize }
type Maps = { counts: Map[usize, usize], groups: Map[usize, Array[usize]], count: usize }
type At = { x: usize }
fn row() -> State { State { items: [], count: 0, name: \"a\" } }";

/// How many bytes one more element of an array takes at most, for these numbers of rounds. A copy would take thousands.
const ELEMENT: u64 = 40;

/// The bytes of a new row.
const ROW: u64 = 48;

/// Runs a step in a variable of its own and in one that a closure shares. Neither makes more in a round than this.
fn assert_step(name: &str, start: &str, step: &str, objects: u64, bytes: u64) {
    assert_step_within(name, start, step, (objects, bytes), (objects, bytes));
}

/// The same, with a limit for each way.
fn assert_step_within(name: &str, start: &str, step: &str, own: (u64, u64), shared: (u64, u64)) {
    let own_code = format!(
        "  let mut {start}
  for n in 0..ROUNDS {{ {step} }}"
    );
    let shared_code = format!(
        "  let mut {start}
  let run = fn(n: usize) {{ {step} }}
  for n in 0..ROUNDS {{ run(n) }}"
    );
    for (kind, main, (objects, bytes)) in [("own", own_code, own), ("shared", shared_code, shared)]
    {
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
    let maps = "maps = Maps { counts: Map.new(), groups: Map.new(), count: 0 }";
    let update = "maps.counts = maps.counts.update(n % 9, fn(old) old.unwrap_or(0) + 1)";
    assert_step("update", maps, update, 0, 0);
    let groups = "maps.groups = maps.groups.update(n % 2, fn(old) old.unwrap_or([]).push(n))";
    assert_step("groups", maps, groups, 0, ELEMENT);
    // What the function of `update` adds comes from another record. The closure that shares the variables is
    // called and not put in its place, so the record in the variable and what the map changes are new each
    // time. The array in the map is not copied.
    let start = format!("{maps}\n  let given = Array.repeat(row(), 3)");
    let beside = "let other = given[n % 3]; maps.groups = \
                  maps.groups.update(n % 2, fn(old) old.unwrap_or([]).push(other.count))";
    assert_step_within(
        "beside",
        &start,
        beside,
        (0, ELEMENT),
        (2, ELEMENT + 2 * ROW),
    );
}

// [EXP-07]
#[test]
fn a_step_on_an_array_in_an_array_makes_nothing() {
    let grid = "grid: Array[Array[usize]] = [[0, 0, 0], [0, 0, 0]]";
    assert_step("row", grid, "grid[n % 2] = grid[n % 2].push(n)", 0, ELEMENT);
    assert_step("cell", grid, "grid[n % 2][n % 3] = n", 0, 0);
    let more = "grid[n % 2][n % 2] += grid[(n + 1) % 2][n % 3]";
    assert_step("cells", grid, more, 0, 0);
}

/// Whatever says the position, the array in the row and the array with the rows stay. Only the row is made anew.
// [EXP-07]
#[test]
fn a_step_on_an_element_copies_no_array_however_its_position_is_written() {
    let positions = [
        ("constant", "", "1"),
        ("calculated", "", "n % 2"),
        ("last", "", "rows.len() - 1"),
        ("counter", "let mut i: usize = 0", "i"),
        ("next", "let mut i: usize = 0", "(i + 1) % 2"),
        ("field", "let at = At { x: 1 }", "at.x"),
        (
            "element",
            "let order: Array[usize] = [1, 0]",
            "order[n % 2]",
        ),
    ];
    for (name, declared, position) in positions {
        let start = format!("rows = [row(), row()]; {declared}");
        let changed = if declared.contains("mut") {
            "i = (i + 1) % 2"
        } else {
            "()"
        };
        let step = format!("rows[{position}].items = rows[{position}].items.push(n); {changed}");
        let main = format!(
            "  let mut {start}
  for n in 0..ROUNDS {{ {step} }}"
        );
        let made = waste::each_round(&format!("position_{name}"), TYPES, &main);
        assert!(
            made.objects <= 1 && made.bytes <= ELEMENT + ROW,
            "{name}: {made:?}"
        );
    }
}
