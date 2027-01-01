//! Single steps, each of which changes a place.
//!
//! A step is a pattern in which `@` and a letter stand for something random. A place has one text in a step, as in a
//! program that people write, so its position is calculated again wherever the step names it.

use crate::random_programs::numbers::Random;

/// What the code around a step allows in it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Around {
    pub(super) closures: Closures,
    pub(super) handled: Handled,
}

/// Which closures and clauses a program has. One that names a variable shares it in the whole function.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Closures {
    /// None that name a variable that changes.
    None,
    /// Any, but not those with a name.
    #[default]
    Some,
    /// Also `next` and `bump`, which change variables.
    Declared,
}

/// What stops a step in its middle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Handled {
    #[default]
    Nothing,
    /// The step is in an `attempt`.
    Failures,
    /// The step is in a `handle` of `Ask`.
    Questions,
}

/// What a piece of code needs around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needs {
    Nothing,
    Closures,
    Failures,
    Questions,
}

/// Positions of a row, which are less than 3.
const POSITIONS: &[(Needs, &str)] = &[
    (Needs::Nothing, "1"),
    (Needs::Nothing, "n % 3"),
    (Needs::Nothing, "n % 3"),
    (Needs::Nothing, "i % 3"),
    (Needs::Nothing, "i % 3"),
    (Needs::Nothing, "(i + 1) % 3"),
    (Needs::Nothing, "at.x"),
    (Needs::Nothing, "state.at.x"),
    (Needs::Nothing, "order[n % 3]"),
    (Needs::Nothing, "order[i % 3]"),
    (Needs::Nothing, "rows.len() - 1"),
    (Needs::Nothing, "top(i)"),
    (Needs::Closures, "next()"),
    (Needs::Questions, "Ask.next(n) % 3"),
];

/// Positions in an array of numbers, which are less than 2.
const CELLS: &[(Needs, &str)] = &[
    (Needs::Nothing, "0"),
    (Needs::Nothing, "n % 2"),
    (Needs::Nothing, "i % 2"),
    (Needs::Nothing, "@A.len() - 1"),
    (Needs::Closures, "next() % 2"),
];

/// Arrays of numbers. `@P` is a position.
const ARRAYS: &[&str] = &[
    "items",
    "state.items",
    "state.row.items",
    "rows[@P].items",
    "rows[@P].items",
    "rows[@P].items",
    "grid[@P]",
    "grid[@P]",
    "grid[@P]",
    "state.rows[@P].items",
    "state.grid[@P]",
    "cube[@P][@P]",
];

const ROWS: &[&str] = &[
    "rows[@P]",
    "rows[@P]",
    "rows[@P]",
    "state.row",
    "state.rows[@P]",
];

const MARKS: &[&str] = &["rows[@P].marks", "state.row.marks", "state.rows[@P].marks"];

const GROUPS: &[&str] = &["groups", "state.groups", "state.groups"];

/// Numbers. Some of them change the place of the step, its position, or somebody who has it.
const VALUES: &[(Needs, &str)] = &[
    (Needs::Nothing, "n"),
    (Needs::Nothing, "n"),
    (Needs::Nothing, "n + 10"),
    (Needs::Nothing, "7"),
    (Needs::Nothing, "i"),
    (Needs::Nothing, "state.count % 9"),
    (Needs::Nothing, "@A.len()"),
    (Needs::Nothing, "@A[0] % 50"),
    (Needs::Nothing, "given(@A)"),
    (Needs::Nothing, "same(@A).len()"),
    (Needs::Nothing, "{ i = i + 1; n }"),
    (Needs::Nothing, "{ i = i + 1; n }"),
    (Needs::Nothing, "{ kept = kept.push(@A); n }"),
    (Needs::Nothing, "{ @A = some(n); 3 }"),
    (Needs::Nothing, "{ let now = @A; now[1] % 50 }"),
    (Needs::Nothing, "{ rows = before; 4 }"),
    (Needs::Nothing, "{ old = state; 5 }"),
    (Needs::Closures, "bump(n)"),
    (Needs::Closures, "bump(n)"),
    (Needs::Failures, "checked(n)?"),
    (Needs::Failures, "checked(n + 1)?"),
    (Needs::Questions, "Ask.next(n)"),
    (Needs::Questions, "Ask.next(n + 1)"),
];

/// Numbers whose calculation changes something that the rest of the step reads.
const CHANGES: &[(Needs, &str)] = &[
    (Needs::Nothing, "{ i = i + 1; n }"),
    (Needs::Nothing, "{ i = i + 2; 3 }"),
    (Needs::Nothing, "{ state.at.x = (state.at.x + 1) % 3; n }"),
    (Needs::Nothing, "{ @A = [n, 8]; 3 }"),
    (Needs::Nothing, "{ rows = before; 4 }"),
    (Needs::Nothing, "{ state = old; 5 }"),
    (Needs::Closures, "bump(n)"),
    (Needs::Closures, "next()"),
    (Needs::Questions, "Ask.next(n)"),
];

const STEPS: &[&str] = &[
    // One array.
    "@A = @A.push(@V)",
    "@A = @A.push(@V)",
    "@A = @A.push(@V)",
    "@A[@C] = @V",
    "@A[@C] = @V",
    "@A[@C] = @V",
    "@A[@C] += @V",
    "@A[@C] = @A[@C] + @V",
    "@A = @A.set(@C, @V)",
    "@A = @A.concat([@V, 1])",
    "@A = @A.insert(0, @V)",
    "@A = @A.push(@V).push(@V)",
    "@A = { let now = @A; now.push(@V) }",
    "@A = grown(@A, @V)",
    "@A = if @A.len() > 12 { @A.take(9) } else { @A }",
    // Somebody else gets it, or it comes from somewhere else.
    "@A = @B.push(@V)",
    "@A = @B",
    "kept = kept.push(@A)",
    "if true { let one = @A; @A = @A.push(@V); kept = kept.push(one) }",
    "if true { let look = fn() read_items(@A); @A = @A.push(@V); print_line(look()) }",
    // Several go on from the same old array, and each one sees only what it added.
    "if true { let one = roomy(@A, 9); @A = one.push(@V); kept = kept.push(one.push(@V)).push(one) }",
    "if true { let one = roomy(@A, 9); let two = one.push(@V); @A = one.push(@V); kept = kept.push(two.push(@V)).push(two) }",
    "if true { let one = roomy(@A, 9).push(@V); @A = one.push(@V); @B = one.push(@V); kept = kept.push(one) }",
    "if kept.len() > 1 { let all = roomy(kept, [5]); kept = all.push(@A); let more = all.push([@V]); kept = more.push(all[0]) }",
    "if kept.len() > 1 { kept[0] = roomy(kept[0], 9); kept[1] = kept[0].push(@V); kept[0] = kept[0].push(@V) }",
    // Parts of arrays, and parts of parts.
    "kept = kept.push(@A.skip(1)).push(@A.take(1))",
    "kept = kept.push(@A.concat(@B).skip(1).take(2))",
    "kept = kept.push(@A.skip(1).push(@V)).push(@A.take(1).push(@V))",
    "if true { @A = roomy(@A, 9); let part = @A.skip(1); @A = @A.push(@V); kept = kept.push(part.push(@V)).push(part) }",
    "if true { @A = roomy(@A, 9); let part = @A.take(1); @A[@C] = @V; kept = kept.push(part.push(@V)).push(part) }",
    "if true { let mut part = @A.concat(@B).skip(1); part[0] = @V; kept = kept.push(part); @A = part.push(@V) }",
    "if true { let all = @A.concat(@B); let part = all.skip(1).take(2); @A = part.push(@V); kept = kept.push(all) }",
    "@A = @A.concat(@B).skip(@B.len())",
    "@A = @B.concat(@A).take(@B.len()).push(@V)",
    "if true { let mut rest = @A; while rest.len() > 1 { rest = rest.skip(1); kept = kept.push(rest) } }",
    "if kept.len() > 3 { let part = kept.skip(1); kept = part.push(@A); kept = kept.push(part[0].push(@V)) }",
    // What a pattern leaves is a part as well.
    "match @A { [first, ..rest] => { kept = kept.push(rest.push(first)).push(rest) }, _ => { @A = @A.push(@V) } }",
    "match roomy(@A, 9) { [_, second, ..rest] => { @A = rest.push(second); kept = kept.push(rest.push(@V)) }, all => { kept = kept.push(all.push(@V)) } }",
    "if true { let mut left = @A; while let [first, ..rest] = left { kept = kept.push(rest); left = if first > 5 { rest } else { rest.skip(1) } } }",
    // Parts in maps and records.
    "@G = @G.insert(n, @A.skip(1))",
    "@G = @G.update(1, fn(now) now.unwrap_or([]).skip(1).push(n))",
    "if true { let now = roomy(@G.get(1).unwrap_or([]), 9); @G = @G.insert(1, now.push(@V)).insert(2, now.push(@V)) }",
    "@R = { ..@R, items: @A.concat(@R.items).skip(1), count: @V }",
    "if true { @R.items = roomy(@R.items, 9); let one = @R; @R = { ..one, items: one.items.push(@V) }; @S = { ..one, items: one.items.push(@V) } }",
    // A row.
    "@R = { ..@R, items: @R.items.push(@V), count: @V }",
    "@R = { ..@R, count: @V, items: @R.items.push(@V) }",
    "@R = { ..@R, items: @R.items.push(@V) }",
    "@R = { ..@S, items: @R.items.push(@V) }",
    "@R.count += @V",
    "@R = @S",
    "if true { let one = @R; @R.items = @R.items.push(@V); kept = kept.push(one.items) }",
    // Something changes before the step names the place once more.
    "@R = { ..@R, count: @W, items: @R.items.push(@V) }",
    "@R = { ..@R, count: @W, items: @R.items.push(@V) }",
    "@R = { ..@R, count: @W, marks: @R.marks.insert(n, @V) }",
    "@R = Row { count: @W, items: @R.items.push(@W), marks: @R.marks }",
    "@A[@C] = @W + @A[@C]",
    "@A[@C] = @W + @A[@C]",
    "@A = { let now = @W; @A.push(now) }",
    "@A = { let now = @W; @A.push(now) }",
    "@A = if @W > 2 { @A.push(@W) } else { @A.set(@C, @W) }",
    // Maps.
    "@M = @M.insert(n, @V)",
    "@M = @M.update(@V, fn(now) now.unwrap_or(0) + 1)",
    "@M = @M.remove(1)",
    "@G = @G.update(n % 2, fn(now) now.unwrap_or([]).push(n))",
    "@G = @G.update(@V, fn(now) now.unwrap_or([]).push(i))",
    "@G = @G.insert(n, @A)",
    "@G = @G.insert_with(1, [n], fn(now, more) now.concat(more))",
    "kept = kept.push(@G.get(1).unwrap_or([3, 4]))",
    // The whole state.
    "state = { ..state, items: state.items.push(@V), count: @V }",
    "state = { ..state, count: @V, items: state.items.push(n) }",
    "state = { ..state, grid: state.grid.push([@V, 2]).take(3), count: @V }",
    "state.count += @V",
    "state.at.x = @P",
    "old = state",
    "state = old",
    "before = rows",
    "rows = before",
    "state.rows = rows",
    "rows = state.rows",
    "grid = state.grid",
    "state.grid = grid",
    "cube[@P] = grid",
];

/// The places that a step names, each with one text.
#[derive(Default)]
struct Named {
    array: String,
    other_array: String,
    row: String,
    other_row: String,
    marks: String,
    groups: String,
}

/// Writes steps.
pub(super) struct Steps<'program> {
    pub(super) rng: &'program mut Random,
}

impl Steps<'_> {
    /// A step, which can read the number `n`.
    pub(super) fn step(&mut self, around: Around) -> String {
        let named = Named {
            array: self.place(ARRAYS, around),
            other_array: self.place(ARRAYS, around),
            row: self.place(ROWS, around),
            other_row: self.place(ROWS, around),
            marks: self.place(MARKS, around),
            groups: self.place(GROUPS, around),
        };
        let step = self.one(STEPS);
        if around.closures == Closures::None && (step.contains("fn()") || step.contains("push(i)"))
        {
            return self.step(around);
        }
        self.filled(step, &named, around)
    }

    /// An array of numbers that the code around can name.
    pub(super) fn array(&mut self, around: Around) -> String {
        self.place(ARRAYS, around)
    }

    fn place(&mut self, places: &[&'static str], around: Around) -> String {
        let place = self.one(places);
        self.filled(place, &Named::default(), around)
    }

    /// Puts something random in the place of each `@` with a letter.
    fn filled(&mut self, pattern: &str, named: &Named, around: Around) -> String {
        let mut parts = pattern.split('@');
        let mut text = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let mut rest = part.chars();
            let filling = match rest.next().unwrap_or(' ') {
                'A' => named.array.clone(),
                'B' => named.other_array.clone(),
                'R' => named.row.clone(),
                'S' => named.other_row.clone(),
                'M' => named.marks.clone(),
                'G' => named.groups.clone(),
                'P' => self.fitting(POSITIONS, around).to_owned(),
                'C' => {
                    let cell = self.fitting(CELLS, around);
                    self.filled(cell, named, around)
                }
                'V' => {
                    let value = self.fitting(VALUES, around);
                    self.filled(value, named, around)
                }
                'W' => {
                    let value = self.fitting(CHANGES, around);
                    self.filled(value, named, around)
                }
                other => format!("@{other}"),
            };
            text.push_str(&filling);
            text.push_str(rest.as_str());
        }
        text
    }

    pub(super) fn one(&mut self, all: &[&'static str]) -> &'static str {
        let count = u64::try_from(all.len()).unwrap_or(1);
        let at = usize::try_from(self.rng.below(count)).unwrap_or(0);
        all.get(at).copied().unwrap_or_default()
    }

    /// One of the pieces that the code around allows. What needs something is there more often then.
    fn fitting(&mut self, all: &[(Needs, &'static str)], around: Around) -> &'static str {
        let is_there = |needs: Needs| match needs {
            Needs::Nothing => true,
            Needs::Closures => around.closures == Closures::Declared,
            Needs::Failures => around.handled == Handled::Failures,
            Needs::Questions => around.handled == Handled::Questions,
        };
        let is_special = self.rng.below(3) == 0;
        let fitting = all.iter().filter(|(needs, _)| is_there(*needs));
        let special = fitting
            .clone()
            .filter(|(needs, _)| *needs != Needs::Nothing);
        let special: Vec<&'static str> = special.map(|(_, code)| *code).collect();
        if is_special && !special.is_empty() {
            return self.one(&special);
        }
        let fitting: Vec<&'static str> = fitting.map(|(_, code)| *code).collect();
        self.one(&fitting)
    }
}
