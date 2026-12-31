//! What a shared variable can hold: values that are objects, and that change in place if nobody else has them.

use crate::random_programs::numbers::Random;

/// The kind of value in a variable.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Kind {
    #[default]
    Items,
    Text,
    Table,
    Bag,
    Grid,
    Shape,
}

/// The types, how each value is shown, how one gets something more, and how it stays small. What it gets is short:
/// otherwise a value that gets another one in each round has twice as much after each, and the program never ends.
const TYPES: &str = "\
effect Emit { fn item(n: i64) -> i64 }

type Bag = { items: Array[String], table: Map[i64, String], name: String, count: i64 }
type Shape = | Empty | Many(Array[String], String)

fn read_items(v: Array[String]) -> String { v.join(\",\") }
fn grow_items(v: Array[String], s: String) -> Array[String] { v.push(cut_text(s)) }
fn cut_items(v: Array[String]) -> Array[String] { v.map(cut_text).take(6) }

fn read_text(v: String) -> String { v }
fn grow_text(v: String, s: String) -> String { \"${v}${cut_text(s)}\" }
fn cut_text(v: String) -> String { if v.byte_len() > 24 { \"c${v.byte_len()}\" } else { v } }

fn read_table(v: Map[i64, String]) -> String { v.map(fn((k, s)) \"${k}:${s}\").join(\",\") }
fn grow_table(v: Map[i64, String], s: String) -> Map[i64, String] { v.insert(v.len().to_i64(), cut_text(s)) }
fn cut_table(v: Map[i64, String]) -> Map[i64, String] {
  v.filter(fn((k, _)) k < 6).map_values(cut_text)
}

fn read_bag(v: Bag) -> String {
  \"${v.name}/${v.count}/${read_items(v.items)}/${read_table(v.table)}\"
}
fn grow_bag(v: Bag, s: String) -> Bag { { ..v, items: v.items.push(cut_text(s)), count: v.count + 1 } }
fn cut_bag(v: Bag) -> Bag {
  Bag {
    items: cut_items(v.items),
    table: cut_table(v.table),
    name: cut_text(v.name),
    count: v.count % 100,
  }
}

fn read_grid(v: Array[Array[String]]) -> String { v.map(read_items).join(\";\") }
fn grow_grid(v: Array[Array[String]], s: String) -> Array[Array[String]] {
  if v.is_empty() { [[cut_text(s)]] } else { v.set(0, v[0].push(cut_text(s))) }
}
fn cut_grid(v: Array[Array[String]]) -> Array[Array[String]] { v.map(cut_items).take(4) }

fn read_shape(v: Shape) -> String {
  match v {
    Empty => \"empty\"
    Many(items, name) => \"${name}(${read_items(items)})\"
  }
}
fn grow_shape(v: Shape, s: String) -> Shape {
  match v {
    Empty => Many([cut_text(s)], \"many\")
    Many(items, name) => Many(items.push(cut_text(s)), name)
  }
}
fn cut_shape(v: Shape) -> Shape {
  match v {
    Empty => Empty
    Many(items, name) => Many(cut_items(items), cut_text(name))
  }
}
";

/// The functions that every kind has, with `KIND` and `TYPE` for its name and its type. They run a function that
/// they get while they still need their value.
const HELPERS: &str = include_str!("helpers.txt");

impl Kind {
    const ALL: [Self; 6] = [
        Self::Items,
        Self::Text,
        Self::Table,
        Self::Bag,
        Self::Grid,
        Self::Shape,
    ];

    pub(super) fn any(rng: &mut Random) -> Self {
        pick(rng, &Self::ALL)
    }

    /// Its name in the functions that are about it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Items => "items",
            Self::Text => "text",
            Self::Table => "table",
            Self::Bag => "bag",
            Self::Grid => "grid",
            Self::Shape => "shape",
        }
    }

    pub(super) fn type_text(self) -> &'static str {
        match self {
            Self::Items => "Array[String]",
            Self::Text => "String",
            Self::Table => "Map[i64, String]",
            Self::Bag => "Bag",
            Self::Grid => "Array[Array[String]]",
            Self::Shape => "Shape",
        }
    }

    /// A new value, which nobody else has. `n` is a number in the code around it.
    pub(super) fn new_value(self, rng: &mut Random, n: &str) -> String {
        let word = pick(rng, &["ash", "birch", "cedar"]);
        match self {
            Self::Items => format!("[\"{word}${{{n}}}\", \"b\"]"),
            Self::Text => format!("\"{word}${{{n}}}\""),
            Self::Table => format!("Map.from_array([({n}, \"{word}\"), (1, \"o${{{n}}}\")])"),
            Self::Bag => format!(
                "Bag {{ items: [\"{word}${{{n}}}\"], table: Map.from_array([(2, \"t${{{n}}}\")]), \
                 name: \"{word}\", count: {n} }}"
            ),
            Self::Grid => format!("[[\"{word}${{{n}}}\"], [\"g\", \"h${{{n}}}\"]]"),
            Self::Shape => format!("Many([\"{word}${{{n}}}\"], \"new\")"),
        }
    }

    /// The value that a variable gets when it changes, from the one that it has.
    pub(super) fn changed(self, rng: &mut Random, variable: &str, n: &str) -> String {
        let v = variable;
        if rng.below(4) == 0 {
            return self.new_value(rng, n);
        }
        if rng.below(3) == 0 {
            return format!("grow_{}({v}, \"g${{{n}}}\")", self.name());
        }
        let own: &[&str] = match self {
            Self::Items => &[
                "V.push(\"p${N}\")",
                "[]",
                "if V.is_empty() { V } else { V.set(0, \"s${N}\") }",
                "V.take(1)",
                "V.insert(0, \"i${N}\")",
                "if V.is_empty() { V } else { V.remove(0) }",
                "V.concat([\"c${N}\"])",
                "if V.is_empty() { V } else { [V[0]] }",
            ],
            Self::Text => &["\"${V}a${N}\"", "\"\"", "V.replace(\"a\", \"o\")"],
            Self::Table => &[
                "V.insert(N, \"i${N}\")",
                "V.remove(1)",
                "Map.new()",
                "V.update(1, fn(old) \"${old.unwrap_or(\"\")}u${N}\")",
            ],
            Self::Bag => &[
                "{ ..V, items: V.items.push(\"p${N}\") }",
                "{ ..V, items: [], count: N }",
                "{ ..V, table: V.table.insert(N, \"i${N}\") }",
                "{ ..V, name: \"${V.name}${N}\" }",
            ],
            Self::Grid => &[
                "V.push([\"p${N}\"])",
                "[]",
                "V.map(fn(row) row.push(\"m${N}\"))",
                "if V.is_empty() { V } else { V.set(0, [\"s${N}\"]) }",
                "V.take(1)",
            ],
            Self::Shape => &["Empty", "Many([\"m${N}\"], read_shape(V))"],
        };
        let own = pick(rng, own).replace('V', "\u{1}").replace('N', "\u{2}");
        own.replace('\u{1}', v).replace('\u{2}', n)
    }

    /// A function of the library that gives a new value of the kind and runs `code` in between. The code can read
    /// the number `n`.
    pub(super) fn through_library(self, rng: &mut Random, variable: &str, code: &str) -> String {
        let forms: &[&str] = match self {
            Self::Items | Self::Shape => &[
                "V.map(fn(s) { let n = 1; CODE; \"${s}m\" })",
                "V.filter(fn(s) { let n = 2; CODE; s.byte_len() > 1 })",
                "V.sort_by(fn(s) { let n = 3; CODE; s })",
                "cut_items(V.fold(V, fn(all, s) { let n = 4; CODE; all.push(s) }))",
                "cut_items(V.fold([], fn(all: Array[String], s) { let n = 4; CODE; all.concat([s, \"f\"]) }))",
                "cut_items(V.flat_map(fn(s) { let n = 5; CODE; [s, \"f\"] }))",
            ],
            Self::Text => &["V.split(\"a\").map(fn(s) { let n = 1; CODE; \"${s}m\" }).join(\"a\")"],
            Self::Table | Self::Bag => &[
                "V.map_values(fn(s) { let n = 1; CODE; \"${s}m\" })",
                "V.filter(fn((k, s)) { let n = 2; CODE; s.byte_len() > 1 || k > 2 })",
                "V.update(1, fn(old) { let n = 3; CODE; \"${old.unwrap_or(\"none\")}u\" })",
                "V.insert_with(1, \"w\", fn(old, more) { let n = 4; CODE; \"${old}${more}\" })",
            ],
            Self::Grid => &[
                "V.map(fn(row) { let n = 1; CODE; row.push(\"r\") })",
                "V.filter(fn(row) { let n = 2; CODE; !row.is_empty() })",
                "cut_grid(V.fold(V, fn(all, row) { let n = 4; CODE; all.push(row) }))",
            ],
        };
        let form = pick(rng, forms)
            .replace("CODE", "\u{2}")
            .replace('V', "\u{1}");
        form.replace('\u{1}', variable).replace('\u{2}', code)
    }

    /// A part of the value, and the kind that it has, if there is always one. A step can change only this part.
    pub(super) fn part(self, rng: &mut Random, variable: &str) -> Option<(String, Kind)> {
        let field = |name: &str| format!("{variable}.{name}");
        match self {
            Self::Bag => Some(match rng.below(3) {
                0 => (field("items"), Self::Items),
                1 => (field("table"), Self::Table),
                _ => (field("name"), Self::Text),
            }),
            Self::Items | Self::Text | Self::Table | Self::Grid | Self::Shape => None,
        }
    }

    /// An element of the value, if there can be one, and its kind.
    pub(super) fn element(self) -> Option<Kind> {
        match self {
            Self::Items => Some(Self::Text),
            Self::Grid => Some(Self::Items),
            Self::Text | Self::Table | Self::Bag | Self::Shape => None,
        }
    }
}

/// The types and functions that all programs have.
pub(super) fn declarations() -> String {
    let helpers = Kind::ALL.map(|kind| {
        let helpers = HELPERS.replace("KIND", kind.name());
        helpers.replace("TYPE", kind.type_text())
    });
    format!("{TYPES}{}", helpers.concat())
}

/// One of some things, of which there is at least one.
pub(super) fn pick<T: Copy + Default>(rng: &mut Random, all: &[T]) -> T {
    let count = u64::try_from(all.len()).unwrap_or(1);
    let at = usize::try_from(rng.below(count)).unwrap_or(0);
    all.get(at).copied().unwrap_or_default()
}
