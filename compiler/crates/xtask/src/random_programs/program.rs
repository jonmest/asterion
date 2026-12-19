//! A whole random Asterion program.

use super::body;
use super::numbers::Random;
use super::values::{self, Choice, Field, Names, Scalar};

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed);
    let fields = record_fields(&mut rng);
    let choice = choice_shape(&mut rng);
    let mut text = String::from("import std/console with Console\n\n");
    text.push_str(&record_type(&fields));
    text.push_str(&choice_type(&choice));
    text.push_str(&value_helpers(&mut rng));
    text.push_str(&recursive_helpers(&mut rng));
    text.push_str(choice_text());
    let main_body = body::body(&mut rng, &fields, &choice);
    text.push_str(&main_function(&main_body));
    text
}

fn record_fields(rng: &mut Random) -> Vec<Field> {
    let count = 2 + usize::try_from(rng.below(3)).unwrap_or(0);
    let mut fields = Vec::new();
    for position in 0..count {
        fields.push(Field {
            name: format!("f{position}"),
            ty: Scalar::random(rng),
        });
    }
    fields
}

fn choice_shape(rng: &mut Random) -> Choice {
    let one = Scalar::random(rng);
    let left = Scalar::random(rng);
    let right = Scalar::random(rng);
    let picked = rng.below(3);
    Choice {
        one,
        left,
        right,
        picked,
    }
}

fn record_type(fields: &[Field]) -> String {
    let mut members = Vec::new();
    for field in fields {
        members.push(format!("{}: {}", field.name, field.ty.ty()));
    }
    format!(
        "type RanRec = {{ {} }} deriving (Eq, Debug)\n\n",
        members.join(", ")
    )
}

fn choice_type(choice: &Choice) -> String {
    format!(
        "type RanChoice =\n  | RanEmpty\n  | RanOne({})\n  | RanPair {{ left: {}, right: {} }}\n  \
         deriving (Eq, Debug)\n\n",
        choice.one.ty(),
        choice.left.ty(),
        choice.right.ty(),
    )
}

fn value_helpers(rng: &mut Random) -> String {
    let mut names = Names::default();
    names.add(Scalar::I32, "x");
    let i32_body = format!("x + {}", values::i32_expr(rng, 2, &names));
    let mut names = Names::default();
    names.add(Scalar::I64, "x");
    let i64_body = format!("x + {}", values::i64_expr(rng, 2, &names));
    let mut names = Names::default();
    names.add(Scalar::F64, "x");
    let f64_body = format!("x + {}", values::f64_expr(rng, 2, &names));
    format!(
        "fn ran_i32(x: i32) -> i32 {{ {i32_body} }}\n\n\
         fn ran_i64(x: i64) -> i64 {{ {i64_body} }}\n\n\
         fn ran_f64(x: f64) -> f64 {{ {f64_body} }}\n\n"
    )
}

fn recursive_helpers(rng: &mut Random) -> String {
    let first_base = rng.range(-4, 4);
    let second_base = rng.range(-4, 4);
    format!(
        "fn ran_ping(n: i32) -> i32 {{\n  if n <= 0 {{ {first_base} }} else {{ n + ran_pong(n - 1) }}\n\
         }}\n\n\
         fn ran_pong(n: i32) -> i32 {{\n  if n <= 0 {{ {second_base} }} else {{ n * 2 + ran_ping(n - 1) }}\n\
         }}\n\n\
         fn ran_sum(n: i32, acc: i32) -> i32 {{\n  if n <= 0 {{ acc }} else {{ ran_sum(n - 1, acc + n) }}\n\
         }}\n\n"
    )
}

fn choice_text() -> &'static str {
    "fn ran_choice_text(choice: RanChoice) -> String {\n  match choice {\n    RanEmpty => \
     \"empty\"\n    RanOne(value) => \"one:${value}\"\n    RanPair { left, right } => \
     \"pair:${left}:${right}\"\n  }\n}\n\n"
}

fn main_function(body: &str) -> String {
    format!("fn main() -> Unit does Console {{\n{body}}}\n")
}
