//! Compares the numbers of today with `costs.txt`. `ASTERION_COSTS_WRITE=1` writes them.

use std::env;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use super::costs::{self, Build, Cost, Kept, Reason, TooMuch};
use super::measured;
use super::program::{self, Kind};

/// Compares the numbers in programs of one kind.
fn compare(kind: Kind) {
    let file = program::folder().join("costs.txt");
    let kept = costs::parsed(&fs::read_to_string(&file).unwrap());
    let now = measured::costs(&program::pairs(), kind);
    let build = if measured::is_optimized() {
        Build::Optimized
    } else {
        Build::Quick
    };
    let (at, name, report) = match kind {
        Kind::Plain => (0, "without", "cheaper.txt"),
        Kind::Server => (1, "with", "cheaper-with-a-server.txt"),
    };
    let mut problems: Vec<String> = Vec::new();
    let mut cheaper = String::new();
    for (title, cost) in &now {
        let Some(kept) = kept.get(title) else {
            problems.push(format!("{title} has no line"));
            continue;
        };
        let Kept { cost: before, .. } = kept[at];
        if costs::is_cheaper(*cost, &kept[at]) {
            writeln!(
                cheaper,
                "{title}, {name} a server:\n  now  {cost:?}\n  kept {before:?}"
            )
            .unwrap();
        }
        if let Some(problem) = costs::problem(*cost, &kept[at], build) {
            problems.push(format!(
                "{title}: {problem}\n  now  {cost:?}\n  kept {before:?}"
            ));
        }
    }
    fs::write(Path::new(env!("CARGO_TARGET_TMPDIR")).join(report), cheaper).unwrap();
    let gone = kept.keys().filter(|title| !now.contains_key(*title));
    problems.extend(gone.map(|title| format!("{title} has a line and no functions")));
    assert!(
        problems.is_empty(),
        "tests/abstractions/costs.txt, programs {name} a server (for one element, clean and by hand):\n{}",
        problems.join("\n")
    );
}

/// Writes the numbers of both kinds, below the comment that the file begins with.
fn write() {
    assert!(
        measured::is_optimized(),
        "build the runtime library with all optimizations: `just runtime`"
    );
    let file = program::folder().join("costs.txt");
    let text = fs::read_to_string(&file).unwrap();
    let kept = costs::parsed(&text);
    let pairs = program::pairs();
    let [plain, server] = Kind::ALL.map(|kind| measured::costs(&pairs, kind));
    let comment = text.lines().take_while(|line| line.starts_with('#'));
    let mut text: String = comment.flat_map(|line| [line, "\n"]).collect();
    for (title, cost) in plain {
        text += &costs::lines_of(&title, [cost, server[&title]], kept.get(&title));
    }
    fs::write(file, text).unwrap();
}

/// Both tests would write the file, so only the first one does.
fn is_told_to_write() -> bool {
    env::var_os("ASTERION_COSTS_WRITE").is_some()
}

// [TYP-84]
#[test]
#[cfg_attr(
    not(target_arch = "x86_64"),
    ignore = "the numbers are those of x86-64"
)]
fn an_abstraction_costs_what_it_costs_by_hand() {
    if is_told_to_write() {
        write();
    } else {
        compare(Kind::Plain);
    }
}

// [TYP-84]
#[test]
#[cfg_attr(
    not(target_arch = "x86_64"),
    ignore = "the numbers are those of x86-64"
)]
fn an_abstraction_costs_what_it_costs_by_hand_in_a_program_with_a_server() {
    if !is_told_to_write() {
        compare(Kind::Server);
    }
}

// [TYP-84]
#[test]
fn a_debt_may_shrink_and_not_grow() {
    let cost = |clean: f64, objects: f64| Cost {
        instructions: [clean, 20.0],
        objects: [objects, 0.0],
    };
    let line = |too_much: Option<TooMuch>| Kept {
        cost: cost(100.0, 1.0),
        reason: too_much.map(|too_much| Reason {
            too_much,
            text: "a reason".to_owned(),
        }),
    };
    let [free, debt] = [None, Some(TooMuch::Debt)].map(line);
    let is_wrong = |clean, objects, kept| {
        costs::problem(cost(clean, objects), kept, Build::Optimized).is_some()
    };
    assert!(!is_wrong(21.0, 0.0, &free));
    assert!(is_wrong(30.0, 0.0, &free));
    assert!(is_wrong(20.0, 1.0, &free));
    assert!(!is_wrong(90.0, 1.0, &debt));
    assert!(is_wrong(90.0, 2.0, &debt));
    assert!(is_wrong(200.0, 1.0, &debt));
    assert_eq!(costs::problem(cost(200.0, 1.0), &debt, Build::Quick), None);
    assert!(costs::problem(cost(200.0, 2.0), &debt, Build::Quick).is_some());
}

// [TYP-84]
#[test]
fn a_paid_debt_is_good_news_and_objects_still_count() {
    let cost = |clean: f64, objects: f64| Cost {
        instructions: [clean, 20.0],
        objects: [objects, 0.0],
    };
    let line = |too_much: Option<TooMuch>| Kept {
        cost: cost(100.0, 1.0),
        reason: too_much.map(|too_much| Reason {
            too_much,
            text: "a reason".to_owned(),
        }),
    };
    let [debt, objects] = [Some(TooMuch::Debt), Some(TooMuch::Objects)].map(line);
    let is_wrong = |clean, objects, kept| {
        costs::problem(cost(clean, objects), kept, Build::Optimized).is_some()
    };
    // A debt that is paid is good news, and turns nothing red.
    assert!(!is_wrong(21.0, 0.0, &debt));
    assert!(costs::is_cheaper(cost(21.0, 0.0), &debt));
    assert!(costs::is_cheaper(cost(90.0, 1.0), &debt));
    assert!(!costs::is_cheaper(cost(100.0, 1.0), &debt));
    assert!(!is_wrong(10.0, 1.0, &objects));
    assert!(is_wrong(10.0, 2.0, &objects));
    assert!(is_wrong(90.0, 1.0, &objects));
}

// [TYP-84]
#[test]
fn a_reason_belongs_to_its_kind_of_program() {
    let text =
        "a/b                                 30.0    20.0   0.0   0.0 |    20.0    20.0   1.0   0.0
  debt: one
  server objects: two
";
    let kept = costs::parsed(text);
    let [plain, server] = &kept["a/b"];
    assert_eq!(
        plain.reason,
        Some(Reason {
            too_much: TooMuch::Debt,
            text: "one".to_owned(),
        })
    );
    assert_eq!(
        server.reason,
        Some(Reason {
            too_much: TooMuch::Objects,
            text: "two".to_owned(),
        })
    );
    let costs = [plain.cost, server.cost];
    assert_eq!(costs::lines_of("a/b", costs, Some(&kept["a/b"])), text);
    // A reason that is not needed any more goes away.
    let free = Cost {
        instructions: [20.0, 20.0],
        objects: [0.0, 0.0],
    };
    let line = costs::lines_of("a/b", [free, free], Some(&kept["a/b"]));
    assert_eq!(line.lines().count(), 1, "{line}");
}
