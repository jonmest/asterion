//! `costs.txt`: what is kept of each pair, and what is wrong with the numbers of today.
//!
//! A line has the title of a pair, and four numbers for each kind of program: the instructions of the clean form and of
//! the one by hand, and their objects. A line below it that begins with two spaces says why one of them is too high.

use std::collections::BTreeMap;

use super::program::Kind;

/// What one element costs in both forms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Cost {
    pub(super) instructions: [f64; 2],
    pub(super) objects: [f64; 2],
}

/// What the clean form takes too much of. The word stands before the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TooMuch {
    /// Instructions, and maybe objects as well.
    Debt,
    /// Only objects.
    Objects,
}

impl TooMuch {
    const ALL: [Self; 2] = [Self::Debt, Self::Objects];

    fn word(self) -> &'static str {
        match self {
            Self::Debt => "debt: ",
            Self::Objects => "objects: ",
        }
    }
}

/// What the clean form takes too much of, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reason {
    pub(super) too_much: TooMuch,
    pub(super) text: String,
}

/// What is kept of a pair for one kind of program.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Kept {
    pub(super) cost: Cost,
    /// What the clean form takes too much of, and why.
    pub(super) reason: Option<Reason>,
}

/// Reads the file.
pub(super) fn parsed(text: &str) -> BTreeMap<String, [Kept; 2]> {
    let mut pairs = BTreeMap::new();
    let mut last = String::new();
    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        if let Some(line) = line.strip_prefix("  ") {
            let kept: &mut [Kept; 2] = pairs.get_mut(&last).unwrap();
            // The longer word first: that of the other kind is empty.
            let kinds = [(1, Kind::Server), (0, Kind::Plain)];
            let found = kinds.into_iter().find_map(|(at, kind)| {
                let line = line.strip_prefix(kind.word())?;
                TooMuch::ALL
                    .into_iter()
                    .find_map(|too_much| Some((at, too_much, line.strip_prefix(too_much.word())?)))
            });
            let (at, too_much, reason) = found.expect(line);
            kept[at].reason = Some(Reason {
                too_much,
                text: reason.to_owned(),
            });
            continue;
        }
        let (title, numbers) = line.split_once(' ').unwrap();
        let mut kinds = numbers.split('|').map(|numbers| {
            let numbers = numbers.split_whitespace();
            let numbers: Vec<f64> = numbers.map(|number| number.parse().unwrap()).collect();
            let [clean, by_hand, objects, objects_by_hand] = numbers[..] else {
                panic!("four numbers for each kind: {line}")
            };
            Kept {
                cost: Cost {
                    instructions: [clean, by_hand],
                    objects: [objects, objects_by_hand],
                },
                reason: None,
            }
        });
        let kept = [(); 2].map(|()| kinds.next().expect(line));
        title.clone_into(&mut last);
        pairs.insert(title.to_owned(), kept);
    }
    pairs
}

/// The lines of a pair. A reason stays only where it is needed.
pub(super) fn lines_of(title: &str, costs: [Cost; 2], kept: Option<&[Kept; 2]>) -> String {
    let numbers = costs.map(|cost| {
        let [clean, by_hand] = cost.instructions;
        let [objects, objects_by_hand] = cost.objects;
        format!("{clean:8.1}{by_hand:8.1}{objects:6.1}{objects_by_hand:6.1}")
    });
    let mut lines = format!("{title:32}{}\n", numbers.join(" |"));
    for ((kind, cost), kept) in Kind::ALL
        .into_iter()
        .zip(costs)
        .zip(kept.into_iter().flatten())
    {
        if let Some(reason) = &kept.reason
            && too_much(cost) == Some(reason.too_much)
        {
            lines += &[
                "  ",
                kind.word(),
                reason.too_much.word(),
                &reason.text,
                "\n",
            ]
            .concat();
        }
    }
    lines
}

/// What the clean form takes more of than the one by hand. The half is for what is rounded.
fn too_much(cost: Cost) -> Option<TooMuch> {
    let [clean, by_hand] = cost.instructions;
    let [objects, objects_by_hand] = cost.objects;
    if clean > by_hand * 1.05 + 0.5 {
        Some(TooMuch::Debt)
    } else if objects > objects_by_hand + 0.1 {
        Some(TooMuch::Objects)
    } else {
        None
    }
}

/// How the runtime library was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Build {
    /// With all optimizations, as programs people get are built.
    Optimized,
    /// Sooner, without the optimization over all crates, which makes more instructions.
    Quick,
}

/// Whether the clean form takes more than its line says. A runtime library that was built sooner, without all
/// optimizations, takes more instructions: then only the objects count.
fn has_grown(now: Cost, kept: Cost, build: Build) -> bool {
    let is_longer = now.instructions[0] > kept.instructions[0] * 1.05 + 1.0;
    (build == Build::Optimized && is_longer) || now.objects[0] > kept.objects[0] + 0.1
}

/// Whether a pair got cheaper, so that its line should say so.
pub(super) fn is_cheaper(now: Cost, kept: &Kept) -> bool {
    let is_free = too_much(now).is_none() && kept.reason.is_some();
    is_free || now.instructions[0] < kept.cost.instructions[0] * 0.95 - 1.0
}

/// What is wrong with a pair, if something is.
pub(super) fn problem(now: Cost, kept: &Kept, build: Build) -> Option<&'static str> {
    let reason = kept.reason.as_ref().map(|reason| reason.too_much);
    match (reason, too_much(now)) {
        (_, None) => None,
        (kept_for, too_much) if kept_for != too_much => Some(match too_much {
            Some(TooMuch::Objects) => "the clean form makes more objects than the one by hand",
            _ => "the clean form takes more instructions than the one by hand",
        }),
        (Some(TooMuch::Objects), _) => (now.objects[0] > kept.cost.objects[0] + 0.1)
            .then_some("the clean form makes more objects than before"),
        _ => has_grown(now, kept.cost, build).then_some("the debt has grown"),
    }
}
