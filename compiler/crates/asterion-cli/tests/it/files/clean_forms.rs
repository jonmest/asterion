//! Each abstraction costs what the same thing costs by hand, in instructions and in objects (decision 0137).
//!
//! `tests/abstractions/` has a file for each subject, with pairs of functions: `map_clean` as people like to write it,
//! and `map_by_hand` as a good programmer would write it to be fast. `costs.txt` beside them has a line for each pair.
//! The clean form may take a twentieth more. One that takes more today is a debt: its line says why, and its numbers may
//! only go down. One that takes no more and makes more objects says why too, and may not make more than that. What got
//! cheaper passes, and `target/tmp/cheaper.txt` says so: `just check` then asks for new numbers. Needs the runtime library
//! and `asterion-steps` next to `asterion`: `just runtime`.
//!
//! `ASTERION_COSTS_WRITE=1` writes the numbers of today, as `just costs-write` does.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;

/// How many elements the functions get. What each more of them costs is counted, so what is done once falls away.
const FEW: u32 = 32;
const MANY: u32 = 64;

/// The subjects that take thousands of instructions for an element. They get a quarter of the elements.
const LONG: [&str; 4] = ["formats", "streams", "tasks", "texts"];

/// The two forms, in the order of the numbers in a line. The program does neither if it is told `input`.
const FORMS: [&str; 2] = ["clean", "by_hand"];

/// A pair of functions.
#[derive(Debug)]
struct Pair {
    subject: String,
    name: String,
    /// The function that makes what both get.
    input: String,
}

impl Pair {
    fn title(&self) -> String {
        format!("{}/{}", self.subject, self.name)
    }
}

/// What one element costs in both forms.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cost {
    instructions: [f64; 2],
    objects: [f64; 2],
}

/// What the clean form takes too much of. The word stands in its line before the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TooMuch {
    /// Instructions, and maybe objects as well.
    Debt,
    /// Only objects.
    Objects,
}

impl TooMuch {
    const ALL: [Self; 2] = [Self::Debt, Self::Objects];

    fn word(self) -> &'static str {
        match self {
            Self::Debt => " debt: ",
            Self::Objects => " objects: ",
        }
    }
}

/// A line of `costs.txt`.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    cost: Cost,
    /// What the clean form takes too much of, and why.
    reason: Option<(TooMuch, String)>,
}

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/abstractions")
}

/// The part of a line between two others.
fn between<'line>(line: &'line str, before: &str, after: &str) -> Option<&'line str> {
    line.strip_prefix(before)?
        .split_once(after)
        .map(|(part, _)| part)
}

/// The pairs of a subject. Each `clean` has its `by_hand`, and both get what one function makes.
fn pairs_of(subject: &str, text: &str) -> Vec<Pair> {
    let mut inputs = BTreeMap::new();
    let mut taken = BTreeMap::new();
    for line in text.lines() {
        if let Some((name, result)) =
            between(line, "pub fn ", " {").and_then(|line| line.split_once("(count: usize) -> "))
        {
            inputs.insert(result, name);
        } else if let Some(line) = between(line, "pub fn ", ") -> ")
            && let Some((name, parameter)) = line.split_once('(')
        {
            let (_, ty) = parameter.split_once(": ").unwrap();
            taken.insert(name, ty);
        }
    }
    let clean = taken
        .iter()
        .filter_map(|(name, ty)| Some((name.strip_suffix("_clean")?, *ty)));
    let pairs: Vec<Pair> = clean
        .map(|(name, ty)| {
            let by_hand = format!("{name}_by_hand");
            assert_eq!(
                taken.get(by_hand.as_str()),
                Some(&ty),
                "{subject}: {by_hand}"
            );
            Pair {
                subject: subject.to_owned(),
                name: name.to_owned(),
                input: (*inputs[ty]).to_owned(),
            }
        })
        .collect();
    assert_eq!(
        pairs.len() * 2,
        taken.len(),
        "{subject} has a function without a pair"
    );
    pairs
}

/// The function of the program that runs a pair. A mark says where a count begins and ends.
fn function_of(pair: &Pair) -> String {
    let Pair {
        subject,
        name,
        input,
    } = pair;
    let is_long = LONG.contains(&subject.as_str());
    let elements = if is_long { "count / 4" } else { "count" };
    let show = "if shown == \"show\" { print_line(result.debug()) }";
    format!(
        "
fn {subject}_{name}(form: String, count: usize, shown: String) -> Unit does Console {{
  let input = {subject}.{input}({elements})
  if form == \"input\" {{ return }}
  mark(\"counted\")
  if form == \"clean\" {{
    let result = {subject}.{name}_clean(input)
    mark(\"-\")
    {show}
  }} else {{
    let result = {subject}.{name}_by_hand(input)
    mark(\"-\")
    {show}
  }}
  // Nobody lets go of the input while it is counted.
  if count == 0 {{ print_line({subject}.{name}_clean(input).debug()) }}
}}
"
    )
}

/// The program that runs the form of the pair that it is told, and shows the result if it is told `show`.
fn program_of(pairs: &[Pair]) -> String {
    let subjects: BTreeSet<&str> = pairs.iter().map(|pair| pair.subject.as_str()).collect();
    let imports = subjects
        .iter()
        .map(|subject| ["import ", subject, "\n"].concat());
    let imports: String = imports.collect();
    let functions: String = pairs.iter().map(function_of).collect();
    let arms = pairs.iter().map(|pair| {
        let Pair { subject, name, .. } = pair;
        format!("    \"{subject}/{name}\" => {subject}_{name}(form, count, shown)\n")
    });
    let arms: Vec<String> = arms.collect();
    let arms = arms.concat();
    format!(
        "import std/system/console
import std/system/env (Env)
{imports}
fn mark(text: String) -> Unit does Console {{ console.print_error(\"mark: ${{text}}\") }}
{functions}
fn main() {{
  let [pair, form, count, shown] = Env.arguments() else {{ return }}
  let count = usize.parse(count).expect(\"a number\")
  match pair {{
{arms}    _ => panic(\"there is no such pair\")
  }}
}}
"
    )
}

/// A tool or a program next to `asterion`.
fn beside(name: &str) -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_asterion")).with_file_name(name)
}

fn succeeded(output: Output) -> Output {
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    output
}

/// Builds the program in a folder of its own, and gives its file.
fn built(pairs: &[Pair]) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("abstractions");
    fs::create_dir_all(folder.join("src")).unwrap();
    for pair in pairs {
        let file = format!("{}.ast", pair.subject);
        fs::copy(self::folder().join(&file), folder.join("src").join(&file)).unwrap();
    }
    fs::write(folder.join("src/main.ast"), program_of(pairs)).unwrap();
    let build = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", "native"])
        .arg(&folder)
        .output();
    succeeded(build.unwrap());
    folder.join("dist/main")
}

/// The instructions of one form of a pair, and what it gave.
fn instructions(program: &Path, title: &str, form: &str, count: u32) -> (f64, String) {
    let counted = Command::new(beside("asterion-steps"))
        .arg(program)
        .args([title, form, &count.to_string(), "show"])
        .output();
    let output = succeeded(counted.expect("`just runtime` builds `asterion-steps`"));
    let text = String::from_utf8(output.stdout).unwrap();
    let (result, steps) = text.split_once("steps: ").unwrap();
    let steps = steps.strip_suffix(" counted\n").unwrap();
    (steps.parse().unwrap(), result.to_owned())
}

/// How many objects the program makes for one form of a pair, with those of what the form gets.
fn objects(program: &Path, title: &str, form: &str, count: u32) -> f64 {
    let ran = Command::new(program)
        .args([title, form, &count.to_string(), "hide"])
        .env("ASTERION_CHECK_OBJECTS", "1")
        .output();
    let output = succeeded(ran.unwrap());
    let errors = String::from_utf8(output.stderr).unwrap();
    let made = errors
        .lines()
        .find_map(|line| between(line, "objects made: ", ","));
    made.unwrap().parse().unwrap()
}

/// What one element costs in both forms of a pair.
fn cost_of(program: &Path, pair: &Pair) -> Cost {
    let title = pair.title();
    let is_long = LONG.contains(&pair.subject.as_str());
    let more = f64::from(MANY - FEW) / if is_long { 4.0 } else { 1.0 };
    let each = |[few, many]: [f64; 2]| ((many - few) / more * 10.0).round() / 10.0;
    let [few, many] = [FEW, MANY].map(|count| {
        let [clean, by_hand] = FORMS.map(|form| instructions(program, &title, form, count));
        assert_eq!(clean.1, by_hand.1, "both forms of {title} give the same");
        [clean.0, by_hand.0]
    });
    let made = |form: &str| [FEW, MANY].map(|count| objects(program, &title, form, count));
    let [few_of_input, many_of_input] = made("input");
    Cost {
        instructions: [each([few[0], many[0]]), each([few[1], many[1]])],
        objects: FORMS.map(|form| {
            let [few, many] = made(form);
            each([few - few_of_input, many - many_of_input])
        }),
    }
}

/// What each pair costs today. The processor stops after each instruction, so each subject has a thread.
fn measured(pairs: &[Pair]) -> BTreeMap<String, Cost> {
    let program = &built(pairs);
    thread::scope(|scope| {
        let subjects = pairs.chunk_by(|one, other| one.subject == other.subject);
        let subjects = subjects.map(|pairs| {
            let costs = pairs
                .iter()
                .map(|pair| (pair.title(), cost_of(program, pair)));
            scope.spawn(|| costs.collect::<Vec<_>>())
        });
        let subjects: Vec<_> = subjects.collect();
        let costs = subjects.into_iter().flat_map(|costs| costs.join().unwrap());
        costs.collect()
    })
}

/// Reads `costs.txt`: a title, four numbers, and after `debt:` or `objects:` a reason.
fn parsed(text: &str) -> BTreeMap<String, Kept> {
    let lines = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let lines = lines.map(|line| {
        let mut reasons = TooMuch::ALL.into_iter().filter_map(|too_much| {
            let (numbers, reason) = line.split_once(too_much.word())?;
            Some((numbers, Some((too_much, reason.to_owned()))))
        });
        let (numbers, reason) = reasons.next().unwrap_or((line, None));
        let mut words = numbers.split_whitespace();
        let title = words.next().unwrap().to_owned();
        let numbers: Vec<f64> = words.map(|word| word.parse().unwrap()).collect();
        let [clean, by_hand, objects_clean, objects_by_hand] = numbers[..] else {
            panic!("four numbers: {line}")
        };
        let cost = Cost {
            instructions: [clean, by_hand],
            objects: [objects_clean, objects_by_hand],
        };
        (title, Kept { cost, reason })
    });
    lines.collect()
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

/// Whether the clean form takes more than its line says. The runtime library takes other numbers of instructions if it was built without the slow steps
/// at the end, as tests may do: then only the objects count.
fn has_grown(now: Cost, kept: Cost) -> bool {
    let is_optimized = env::var("CARGO_PROFILE_RELEASE_LTO").as_deref() != Ok("off");
    let is_longer = now.instructions[0] > kept.instructions[0] * 1.05 + 1.0;
    is_optimized && is_longer || now.objects[0] > kept.objects[0] + 0.1
}

/// What is wrong with a pair, if something is.
fn problem(now: Cost, kept: Option<&Kept>) -> Option<&'static str> {
    let Some(kept) = kept else {
        return Some("it has no line");
    };
    let reason = kept.reason.as_ref().map(|(too_much, _)| *too_much);
    match (reason, too_much(now)) {
        (_, None) => None,
        (kept_for, too_much) if kept_for != too_much => Some(match too_much {
            Some(TooMuch::Objects) => "the clean form makes more objects than the one by hand",
            _ => "the clean form takes more instructions than the one by hand",
        }),
        (Some(TooMuch::Objects), _) => (now.objects[0] > kept.cost.objects[0] + 0.1)
            .then_some("the clean form makes more objects than before"),
        _ => has_grown(now, kept.cost).then_some("the debt has grown"),
    }
}

/// Whether a pair got cheaper, so that its line should say so.
fn is_cheaper(now: Cost, kept: &Kept) -> bool {
    let falls = |now: f64, kept: f64| now < kept * 0.95 - 1.0;
    let is_free = too_much(now).is_none() && kept.reason.is_some();
    is_free || falls(now.instructions[0], kept.cost.instructions[0])
}

fn line_of(title: &str, cost: Cost, reason: Option<&(TooMuch, String)>) -> String {
    let [clean, by_hand] = cost.instructions;
    let [objects, objects_by_hand] = cost.objects;
    let reason = reason.map(|(too_much, reason)| format!("{}{reason}", too_much.word()));
    let reason = reason.unwrap_or_default();
    format!("{title:32}{clean:8.1}{by_hand:8.1}{objects:6.1}{objects_by_hand:6.1}{reason}")
}

// [TYP-84]
#[test]
#[cfg_attr(
    not(target_arch = "x86_64"),
    ignore = "the numbers are those of x86-64"
)]
fn an_abstraction_costs_what_it_costs_by_hand() {
    let mut pairs = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(folder())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    files.sort();
    for file in files
        .iter()
        .filter(|file| file.extension().is_some_and(|end| end == "ast"))
    {
        let subject = file.file_stem().unwrap().to_str().unwrap();
        pairs.extend(pairs_of(subject, &fs::read_to_string(file).unwrap()));
    }
    let file = folder().join("costs.txt");
    let text = fs::read_to_string(&file).unwrap();
    let kept = parsed(&text);
    let now = measured(&pairs);
    if env::var_os("ASTERION_COSTS_WRITE").is_some() {
        let comment = text.lines().take_while(|line| line.starts_with('#'));
        let lines = now.iter().map(|(title, cost)| {
            let reason = kept.get(title).and_then(|kept| kept.reason.as_ref());
            line_of(title, *cost, reason.filter(|_| too_much(*cost).is_some()))
        });
        let lines = comment.map(str::to_owned).chain(lines).collect::<Vec<_>>();
        fs::write(file, lines.join("\n") + "\n").unwrap();
        return;
    }
    let mut problems: Vec<String> = Vec::new();
    for (title, cost) in &now {
        if let Some(problem) = problem(*cost, kept.get(title)) {
            problems.push(format!(
                "{problem}:\n  now  {}",
                line_of(title, *cost, None)
            ));
            problems.extend(
                kept.get(title).map(|kept| {
                    format!("  kept {}", line_of(title, kept.cost, kept.reason.as_ref()))
                }),
            );
        }
    }
    let cheaper = now.iter().filter_map(|(title, cost)| {
        let kept = kept.get(title).filter(|kept| is_cheaper(*cost, kept))?;
        let before = line_of(title, kept.cost, kept.reason.as_ref());
        Some(format!(
            "now  {}\nkept {before}\n",
            line_of(title, *cost, None)
        ))
    });
    let report = Path::new(env!("CARGO_TARGET_TMPDIR")).join("cheaper.txt");
    fs::write(report, cheaper.collect::<String>()).unwrap();
    let gone = kept.keys().filter(|title| !now.contains_key(*title));
    problems.extend(gone.map(|title| format!("{title} has a line and no functions")));
    assert!(
        problems.is_empty(),
        "tests/abstractions/costs.txt (instructions and objects for one element, clean and by hand):\n{}",
        problems.join("\n")
    );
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
        reason: too_much.map(|too_much| (too_much, "a reason".to_owned())),
    };
    let [free, debt, objects] = [None, Some(TooMuch::Debt), Some(TooMuch::Objects)].map(line);
    assert_eq!(problem(cost(21.0, 0.0), Some(&free)), None);
    assert!(problem(cost(30.0, 0.0), Some(&free)).is_some());
    assert!(problem(cost(20.0, 1.0), Some(&free)).is_some());
    assert_eq!(problem(cost(90.0, 1.0), Some(&debt)), None);
    assert!(problem(cost(90.0, 2.0), Some(&debt)).is_some());
    // A debt that is paid is good news, and turns nothing red.
    assert_eq!(problem(cost(21.0, 0.0), Some(&debt)), None);
    assert!(is_cheaper(cost(21.0, 0.0), &debt) && is_cheaper(cost(90.0, 1.0), &debt));
    assert!(!is_cheaper(cost(100.0, 1.0), &debt) && !is_cheaper(cost(101.0, 1.0), &debt));
    assert!(problem(cost(21.0, 0.0), None).is_some());
    assert_eq!(problem(cost(10.0, 1.0), Some(&objects)), None);
    assert!(problem(cost(10.0, 2.0), Some(&objects)).is_some());
    assert!(problem(cost(90.0, 1.0), Some(&objects)).is_some());
}
