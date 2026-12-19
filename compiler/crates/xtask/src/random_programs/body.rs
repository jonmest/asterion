//! The body of `main` of a random program.

use super::numbers::Random;
use super::values::{self, Choice, Field, Names, Scalar};

fn line(body: &mut String, text: &str) {
    body.push_str("  ");
    body.push_str(text);
    body.push('\n');
}

fn let_line(body: &mut String, name: &str, ty: &str, expr: &str) {
    line(body, &format!("let {name}: {ty} = {expr}"));
}

fn print_var(body: &mut String, name: &str) {
    body.push_str("  Console.print_line(\"");
    body.push_str(name);
    body.push_str("=${");
    body.push_str(name);
    body.push_str("}\")\n");
}

fn print_debug(body: &mut String, name: &str) {
    body.push_str("  Console.print_line(\"");
    body.push_str(name);
    body.push_str("=${");
    body.push_str(name);
    body.push_str(".debug()}\")\n");
}

fn scalars(rng: &mut Random, names: &mut Names, body: &mut String) {
    let value = values::i32_expr(rng, 2, names);
    let_line(body, "v_i32", "i32", &value);
    print_var(body, "v_i32");
    names.add(Scalar::I32, "v_i32");

    let value = values::i64_expr(rng, 2, names);
    let_line(body, "v_i64", "i64", &value);
    print_var(body, "v_i64");
    names.add(Scalar::I64, "v_i64");

    let value = values::f64_expr(rng, 2, names);
    let_line(body, "v_f64", "f64", &value);
    print_var(body, "v_f64");
    names.add(Scalar::F64, "v_f64");

    let value = values::bool_expr(rng, 1, names);
    let_line(body, "v_bool", "Bool", &value);
    print_var(body, "v_bool");
    names.add(Scalar::Bool, "v_bool");

    let first = values::word(rng);
    let second = values::word(rng);
    let value =
        format!("\"{first} i=${{v_i32}} l=${{v_i64}} f=${{v_f64}} b=${{v_bool}} {second}\"");
    let_line(body, "v_text", "String", &value);
    print_var(body, "v_text");
    names.add(Scalar::String, "v_text");

    let value = values::string_expr(rng, names);
    let_line(body, "v_extra", "String", &value);
    print_var(body, "v_extra");
}

fn arithmetic(rng: &mut Random, names: &mut Names, body: &mut String) {
    let dividend = values::i32_expr(rng, 1, names);
    let divisor = rng.range(1, 5);
    let value = format!("({dividend}) / {divisor}");
    let_line(body, "v_quot", "i32", &value);
    print_var(body, "v_quot");

    let dividend = values::i32_expr(rng, 1, names);
    let divisor = rng.range(1, 5);
    let value = format!("({dividend}) % {divisor}");
    let_line(body, "v_rem", "i32", &value);
    print_var(body, "v_rem");

    let value = values::i64_expr(rng, 2, names);
    let_line(body, "v_wide", "i64", &value);
    print_var(body, "v_wide");
    names.add(Scalar::I64, "v_wide");

    let value = values::f64_expr(rng, 2, names);
    let_line(body, "v_wide_f", "f64", &value);
    print_var(body, "v_wide_f");
}

fn condition(rng: &mut Random, names: &mut Names, body: &mut String) {
    let cond = values::bool_expr(rng, 1, names);
    let_line(body, "v_cond", "Bool", &cond);
    print_var(body, "v_cond");
    names.add(Scalar::Bool, "v_cond");

    let yes = values::i32_expr(rng, 1, names);
    let no = values::i32_expr(rng, 1, names);
    let value = format!("if v_cond {{ {yes} }} else {{ {no} }}");
    let_line(body, "v_chosen", "i32", &value);
    print_var(body, "v_chosen");
    names.add(Scalar::I32, "v_chosen");
}

fn while_loop(rng: &mut Random, body: &mut String) {
    let start = rng.range(-3, 3);
    let limit = rng.range(2, 8);
    let factor = rng.range(1, 3);
    let add = rng.range(-3, 3);
    line(body, &format!("let mut v_total: i32 = {start}"));
    line(body, "let mut v_step: i32 = 0");
    line(body, &format!("while v_step < {limit} {{"));
    line(
        body,
        &format!("  v_total = v_total + v_step * {factor} + {add}"),
    );
    line(body, "  v_step = v_step + 1");
    line(
        body,
        "  Console.print_line(\"loop step=${v_step} total=${v_total}\")",
    );
    line(body, "}");
    line(
        body,
        "Console.print_line(\"after loop step=${v_step} total=${v_total}\")",
    );
}

fn functions(rng: &mut Random, names: &Names, body: &mut String) {
    let a = rng.range(-5, 5);
    let b = rng.range_i64(-5, 5);
    let f = values::f64_expr(rng, 0, names);
    let n = rng.range(1, 6);
    let value = format!("ran_i32({a})");
    let_line(body, "v_mixed32", "i32", &value);
    print_var(body, "v_mixed32");
    let value = format!("ran_i64({b})");
    let_line(body, "v_mixed64", "i64", &value);
    print_var(body, "v_mixed64");
    let value = format!("ran_f64({f})");
    let_line(body, "v_mixedf", "f64", &value);
    print_var(body, "v_mixedf");
    let value = format!("ran_ping({n})");
    let_line(body, "v_pinged", "i32", &value);
    print_var(body, "v_pinged");
    let value = format!("ran_sum({n}, 0)");
    let_line(body, "v_summed", "i32", &value);
    print_var(body, "v_summed");
}

fn closures(rng: &mut Random, body: &mut String) {
    let factor = rng.range(1, 3);
    let add = rng.range(-4, 4);
    let value = format!("fn(x: i32) -> i32 {{ x * {factor} + {add} }}");
    line(body, &format!("let v_add = {value}"));
    let arg = rng.range(-5, 5);
    let value = format!("v_add({arg})");
    let_line(body, "v_closure", "i32", &value);
    print_var(body, "v_closure");
}

fn int_array(rng: &mut Random, count: usize) -> String {
    let mut parts = Vec::new();
    for _ in 0..count {
        parts.push(format!("{}", rng.range(-6, 6)));
    }
    format!("[{}]", parts.join(", "))
}

fn arrays(rng: &mut Random, body: &mut String) {
    let count = 2 + usize::try_from(rng.below(4)).unwrap_or(0);
    let value = int_array(rng, count);
    let_line(body, "v_arr", "Array[i32]", &value);
    print_debug(body, "v_arr");

    let value = "v_arr.map(v_add)";
    let_line(body, "v_arr_mapped", "Array[i32]", value);
    print_debug(body, "v_arr_mapped");

    let divisor = rng.range(1, 5);
    let remainder = rng.range(0, divisor - 1);
    let value = format!("v_arr.filter(fn(x: i32) x % {divisor} == {remainder})");
    let_line(body, "v_arr_filtered", "Array[i32]", &value);
    print_debug(body, "v_arr_filtered");

    let_line(body, "v_arr_len", "usize", "v_arr.len()");
    print_var(body, "v_arr_len");
}

fn lists(rng: &mut Random, body: &mut String) {
    let count = 2 + usize::try_from(rng.below(4)).unwrap_or(0);
    let value = int_array(rng, count);
    let_line(body, "v_list", "List[i32]", &value);
    print_debug(body, "v_list");

    let factor = rng.range(1, 3);
    let add = rng.range(-4, 4);
    let value = format!("v_list.map(fn(x: i32) x * {factor} + {add})");
    let_line(body, "v_list_mapped", "List[i32]", &value);
    print_debug(body, "v_list_mapped");

    let divisor = rng.range(1, 5);
    let remainder = rng.range(0, divisor - 1);
    let value = format!("v_list.filter(fn(x: i32) x % {divisor} == {remainder})");
    let_line(body, "v_list_filtered", "List[i32]", &value);
    print_debug(body, "v_list_filtered");

    let_line(body, "v_list_len", "usize", "v_list.len()");
    print_var(body, "v_list_len");
}

fn options(rng: &mut Random, body: &mut String) {
    let cond = values::bool_expr(rng, 1, &Names::default());
    let payload = values::i32_expr(rng, 1, &Names::default());
    let value = format!("if {cond} {{ Some({payload}) }} else {{ None }}");
    let_line(body, "v_opt", "Option[i32]", &value);
    print_debug(body, "v_opt");

    let factor = rng.range(1, 4);
    let value = format!("v_opt.map(fn(x: i32) x * {factor} + 1)");
    let_line(body, "v_opt_mapped", "Option[i32]", &value);
    print_debug(body, "v_opt_mapped");

    let fallback = rng.range(-4, 4);
    line(body, "let v_opt_value: i32 = match v_opt_mapped {");
    line(body, "  Some(n) => n");
    line(body, &format!("  None => {fallback}"));
    line(body, "}");
    print_var(body, "v_opt_value");

    let cond = values::bool_expr(rng, 1, &Names::default());
    let payload = values::i32_expr(rng, 1, &Names::default());
    let word = values::word(rng);
    let value = format!("if {cond} {{ Ok({payload}) }} else {{ Err(\"{word}\") }}");
    let_line(body, "v_res", "Result[i32, String]", &value);
    print_debug(body, "v_res");

    let add = rng.range(1, 4);
    let value = format!("v_res.map(fn(x: i32) x + {add})");
    let_line(body, "v_res_mapped", "Result[i32, String]", &value);
    print_debug(body, "v_res_mapped");

    line(body, "let v_res_text: String = match v_res_mapped {");
    line(body, "  Ok(n) => \"ok:${n}\"");
    line(body, "  Err(message) => \"err:${message}\"");
    line(body, "}");
    print_var(body, "v_res_text");
}

fn records(rng: &mut Random, names: &Names, fields: &[Field], body: &mut String) {
    let mut parts = Vec::new();
    for field in fields {
        let value = field.ty.expr(rng, 1, names);
        parts.push(format!("{}: {value}", field.name));
    }
    let value = format!("RanRec {{ {} }}", parts.join(", "));
    let_line(body, "v_rec", "RanRec", &value);
    print_debug(body, "v_rec");

    let count = u64::try_from(fields.len()).unwrap_or(1);
    let at = usize::try_from(rng.below(count)).unwrap_or(0);
    if let Some(field) = fields.get(at) {
        let value = field.ty.expr(rng, 1, names);
        let updated = format!("{{ v_rec with {}: {value} }}", field.name);
        let_line(body, "v_rec2", "RanRec", &updated);
        print_debug(body, "v_rec2");
        let access = format!("v_rec2.{}", field.name);
        let_line(body, "v_field", field.ty.ty(), &access);
        print_var(body, "v_field");
    }
}

fn sums(rng: &mut Random, names: &Names, choice: &Choice, body: &mut String) {
    let value = if choice.picked == 0 {
        "RanEmpty".to_owned()
    } else if choice.picked == 1 {
        let one = choice.one.expr(rng, 1, names);
        format!("RanOne({one})")
    } else {
        let left = choice.left.expr(rng, 1, names);
        let right = choice.right.expr(rng, 1, names);
        format!("RanPair {{ left: {left}, right: {right} }}")
    };
    let_line(body, "v_choice", "RanChoice", &value);
    print_debug(body, "v_choice");
    let_line(body, "v_desc", "String", "ran_choice_text(v_choice)");
    print_var(body, "v_desc");
}

/// The statements of `main`, for the record and the sum type of the program.
pub(crate) fn body(rng: &mut Random, fields: &[Field], choice: &Choice) -> String {
    let mut names = Names::default();
    let mut body = String::new();
    scalars(rng, &mut names, &mut body);
    arithmetic(rng, &mut names, &mut body);
    condition(rng, &mut names, &mut body);
    while_loop(rng, &mut body);
    functions(rng, &names, &mut body);
    closures(rng, &mut body);
    arrays(rng, &mut body);
    lists(rng, &mut body);
    options(rng, &mut body);
    records(rng, &names, fields, &mut body);
    sums(rng, &names, choice, &mut body);
    body
}
