//! Which system effects a program needs of its dependencies, and how it gets to them (PKG-11).

use asterion_compile::{Beginning, Compilation, Program, ReachedFrom, Ways};
use asterion_span::{ItemId, UnorderedSet};

use crate::audit::lines::Line;
use crate::program::Files;

/// The effect that stands for foreign code, which can do what no other effect shows (PRG-08).
pub(crate) const FOREIGN: &str = "IO";

/// A system effect that a program needs of a dependency.
pub(crate) struct Need {
    pub(crate) effect: String,
    /// The dependencies whose lines can allow it: the one that the code of the program uses, or, for
    /// a package that the program does not name, those that bring it. There is at least one.
    pub(crate) lines: Vec<String>,
    pub(crate) way: Way,
    /// Whether foreign code is at its end, and not something whose type has the effect.
    pub(crate) is_foreign: bool,
}

/// The shortest way to something that has an effect, in words.
#[derive(PartialEq, Eq)]
pub(crate) struct Way {
    /// Where the program starts, such as `` `main` ``.
    pub(crate) start: String,
    /// What has the effect.
    pub(crate) end: String,
    /// What is between them, such as ``` through `ui.show` ```. Empty if there is nothing.
    pub(crate) steps: String,
}

/// Needs whose effects the program gets in the same place.
pub(crate) struct Together<'program> {
    pub(crate) first: &'program Need,
    pub(crate) effects: Vec<&'program str>,
}

/// These needs with those of one place together, in their order.
pub(crate) fn together<'program>(
    needs: impl IntoIterator<Item = &'program Need>,
) -> Vec<Together<'program>> {
    let mut places: Vec<Together<'program>> = Vec::new();
    for need in needs {
        let mut known = places.iter_mut();
        let known = known
            .find(|place| place.first.way == need.way && place.first.is_foreign == need.is_foreign);
        match known {
            Some(place) => place.effects.push(&need.effect),
            None => places.push(Together {
                first: need,
                effects: vec![&need.effect],
            }),
        }
    }
    places
}

/// What the program that `files` make of `compilation` needs of the packages in `lines`: from `main`
/// or, without one, from everything that is public in it, and from its tests.
pub(crate) fn needs(compilation: &Compilation, lines: &[Line], files: Files) -> Vec<Need> {
    let Some(program) = compilation.program.as_ref().filter(|_| !lines.is_empty()) else {
        return Vec::new();
    };
    let graph = program.links(&|item| compilation.package_of(item.file).is_some());
    let mut foreign = UnorderedSet::default();
    for function in &program.foreign {
        foreign.insert(function.id);
    }
    let start = if program.main.is_some() {
        Beginning::Main
    } else {
        Beginning::Items(&compilation.public)
    };
    let beginnings: &[Beginning<'_>] = match files {
        Files::Program => &[start],
        Files::WithTests => &[Beginning::Tests],
        Files::Everything => &[start, Beginning::Tests],
    };
    let packages = lines.iter().flat_map(|line| line.brings.iter().copied());
    let mut packages: Vec<usize> = packages.collect();
    packages.sort_unstable();
    packages.dedup();
    let mut needs: Vec<Need> = Vec::new();
    for package in packages {
        for beginning in beginnings {
            let ways = graph.ways(*beginning, &|from, to| {
                let to = compilation.package_of(to.file);
                match place(compilation, from) {
                    0 => to == Some(0) || to == Some(package),
                    _ => to.is_some(),
                }
            });
            let found = Found {
                names: Names {
                    compilation,
                    program,
                },
                foreign: &foreign,
                ways: &ways,
            };
            for (effect, item) in found.effects() {
                let lines = lines_for(lines, package);
                let mut known = needs.iter();
                let is_enough = |need: &Need| need.lines.iter().all(|line| lines.contains(line));
                if known.any(|need| need.effect == effect && is_enough(need)) {
                    continue;
                }
                needs.push(Need {
                    effect,
                    lines,
                    way: found.names.way(&ways.way_to(item)),
                    is_foreign: foreign.contains(&item),
                });
            }
        }
    }
    needs
}

/// The place of the package of a declaration in the list of all packages. A test is always one of the
/// program itself, which is the first one.
fn place(compilation: &Compilation, from: ReachedFrom) -> usize {
    match from {
        ReachedFrom::Item(item) => compilation.package_of(item.file).unwrap_or_default(),
        ReachedFrom::Test(_) => 0,
    }
}

/// The names of the lines that are about the package at this place.
fn lines_for(lines: &[Line], package: usize) -> Vec<String> {
    let own = lines.iter().find(|line| line.package == package);
    let bringing = lines.iter().filter(|line| line.brings.contains(&package));
    match own {
        Some(own) => vec![own.name.clone()],
        None => bringing.map(|line| line.name.clone()).collect(),
    }
}

/// What the program reaches through one package.
struct Found<'program> {
    names: Names<'program>,
    /// The functions of foreign code.
    foreign: &'program UnorderedSet<ItemId>,
    ways: &'program Ways,
}

impl Found<'_> {
    /// Each system effect with the nearest declaration that has it.
    fn effects(&self) -> Vec<(String, ItemId)> {
        let compilation = self.names.compilation;
        let mut effects = Vec::new();
        let found = self.ways.found().iter().copied();
        let is_other = |item: &ItemId| compilation.package_of(item.file) != Some(0);
        let mut others = found.clone().filter(is_other);
        let foreign = others.find(|item| self.foreign.contains(item));
        if let Some(item) = foreign {
            effects.push((FOREIGN.to_owned(), item));
        }
        // What a package gives is what the program itself uses of it. A package that needs another
        // one has the effects of that in its own types, or a handler for them.
        let used = found.filter(|item| {
            let before = self.ways.before(*item);
            before.is_some_and(|before| place(compilation, before) == 0)
        });
        for item in used {
            for effect in compilation.given.get(&item).into_iter().flatten() {
                if !effects.iter().any(|(known, _)| known == effect) {
                    effects.push((effect.clone(), item));
                }
            }
        }
        effects
    }
}

/// The names of the declarations of a program.
struct Names<'program> {
    compilation: &'program Compilation,
    program: &'program Program,
}

impl Names<'_> {
    fn way(&self, way: &[ReachedFrom]) -> Way {
        let mut names = way.iter().map(|step| self.step(*step));
        let start = names.next().unwrap_or_default();
        let end = names.next_back().unwrap_or_default();
        let between: Vec<_> = names.collect();
        let steps = if between.is_empty() {
            String::new()
        } else {
            format!(" through {}", between.join(", then "))
        };
        Way { start, end, steps }
    }

    fn step(&self, step: ReachedFrom) -> String {
        match step {
            ReachedFrom::Test(index) => self.program.tests.get(index).map_or_else(
                || "a test".to_owned(),
                |test| format!("the test \"{}\" in `{}`", test.name, test.module),
            ),
            ReachedFrom::Item(item) => self.item(item),
        }
    }

    fn item(&self, item: ItemId) -> String {
        if self.program.main.as_ref().map(|main| main.function) == Some(item) {
            return "`main`".to_owned();
        }
        let module = self.compilation.module_with(item).unwrap_or_default();
        let mut implementations = self.program.implementations.iter();
        if let Some(implementation) = implementations.find(|found| found.id == item) {
            return format!("`impl {}` in `{module}`", implementation.name);
        }
        let functions = self.program.functions.iter();
        let mut functions = functions.map(|function| (function.id, &function.name));
        let foreign = self.program.foreign.iter();
        let mut foreign = foreign.map(|function| (function.id, &function.name));
        let is_it = |(id, _): &(ItemId, &String)| *id == item;
        let function = functions.find(is_it).or_else(|| foreign.find(is_it));
        let name = function.map_or("", |(_, name)| name);
        // A function of an implementation is called after it, as in `impl Show for Order.show`.
        if name.starts_with("impl ") {
            return format!("`{name}` in `{module}`");
        }
        format!("`{module}.{name}`")
    }
}
