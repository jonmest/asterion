//! What formatted code looks like.

use asterion_fmt::FormatError;

const MESSY: &str = include_str!("../cases/messy.ast");

// [ARC-24]
#[test]
fn messy_code_becomes_tidy() {
    let formatted = asterion_fmt::format(MESSY).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    insta::assert_snapshot!(formatted);
}

// [TYP-67]
#[test]
fn names_for_the_outside_stay_beside_the_names_in_the_code() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    assert_eq!(
        tidy("type A={user_id   as  \"id\" :u32,b:u8}deriving(Eq,Codec( names :\"camelCase\" ))\n"),
        "type A = { user_id as \"id\": u32, b: u8 } deriving (Eq, Codec(names: \"camelCase\"))\n"
    );
    assert_eq!(
        tidy("opaque type A={b:u8}deriving(Decode(a,\n  names:\n\"camelCase\"),Encode)\n"),
        "opaque type A = { b: u8 } deriving (Decode(a, names: \"camelCase\"), Encode)\n"
    );
    assert_eq!(
        tidy("type A=|B  as \"b\"|C as\"c\"(i32)|D as \"d\"{at:u8}\n"),
        "type A = B as \"b\" | C as \"c\" (i32) | D as \"d\" { at: u8 }\n"
    );
}

// [TYP-101]
#[test]
fn a_name_for_several_traits_is_on_one_line() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    let line = "/// Both.\npub trait Codec = Encode + b.Decode + Eq\n";
    assert_eq!(
        tidy("/// Both.\npub  trait Codec=Encode+b . Decode\n   +Eq\n"),
        line
    );
    assert_eq!(tidy(line), line);
    let with_comment = "trait Codec = Encode + // one\n  Decode\n";
    assert_eq!(tidy(with_comment), with_comment);
}

// [TYP-80]
#[test]
fn all_other_names_stay_at_the_end_of_their_variant() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    let line = "type A = B | Other(String) as _ deriving (Decode)\n";
    assert_eq!(
        tidy("type A=B|Other( String )as   _   deriving(Decode)\n"),
        line
    );
    assert_eq!(tidy(line), line);
    assert_eq!(
        tidy("type A = |B|Other  as\n_\n"),
        "type A = B | Other as _\n"
    );
}

// [GRM-05]
#[test]
fn the_first_bar_of_a_sum_type_depends_on_the_lines() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    // On one line there is none, however it was written.
    assert_eq!(tidy("type A = | B | C(i32)\n"), "type A = B | C(i32)\n");
    assert_eq!(tidy("type A = B|C(i32)\n"), "type A = B | C(i32)\n");
    // On several lines each variant has one.
    let lines = "type A =\n  | B\n  | C(i32)\n";
    assert_eq!(tidy("type A = B\n | C(i32)\n"), lines);
    assert_eq!(tidy(lines), lines);
    let documented = "type A =\n  /// The first.\n  | B\n  | C\n";
    assert_eq!(tidy("type A =\n  /// The first.\n  B\n  | C\n"), documented);
    assert_eq!(tidy(documented), documented);
    // One variant keeps it, or the type would be an alias.
    assert_eq!(tidy("type A = | B\n"), "type A = | B\n");
    assert_eq!(tidy("type A = B\n"), "type A = B\n");
    // A type that is too long for one line gets one line for each variant.
    let long = format!("type A = {} | {}\n", "B".repeat(60), "C".repeat(60));
    let broken = format!("type A =\n  | {}\n  | {}\n", "B".repeat(60), "C".repeat(60));
    assert_eq!(tidy(&long), broken);
}

// [PRG-76]
#[test]
fn a_main_without_a_result_has_one_space_before_its_body() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    let smallest = "fn main() { print_line(\"hi\") }\n";
    assert_eq!(tidy("fn main(){print_line(\"hi\")}\n"), smallest);
    assert_eq!(tidy(smallest), smallest);
    assert_eq!(tidy("fn main()=run()\n"), "fn main() = run()\n");
    assert_eq!(
        tidy("fn main()does Console{}\n"),
        "fn main() does Console {}\n"
    );
}

// [EXP-29]
#[test]
fn the_trait_for_the_values_of_a_template_stays_beside_their_type() {
    assert_eq!(
        tidy("fn sql(text:Array[String],values:Array[Part]from   q.ToSql)->Query{a}\n"),
        "fn sql(text: Array[String], values: Array[Part] from q.ToSql) -> Query {\n  a\n}\n"
    );
}

// [EXP-29]
#[test]
fn the_text_of_a_template_stays_as_it_is() {
    let code = "let  pattern=regex\"\\w+@\\w+\\.com  \\\\ \\n${ a+b }\\d\"\n";
    let tidy = "let pattern = regex\"\\w+@\\w+\\.com  \\\\ \\n${ a+b }\\d\"\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
}

// [FFI-01]
#[test]
fn a_foreign_function_keeps_its_visibility() {
    let code = "extern \"js\" from \"./page.js\" {\n  pub  fn a( )->String does IO\n  \
                pub ( pkg ) fn b()->i32 does ()\n  fn c()->i32 does ()\n}\n";
    let tidy = "extern \"js\" from \"./page.js\" {\n  pub fn a() -> String does IO\n  \
                pub(pkg) fn b() -> i32 does ()\n  fn c() -> i32 does ()\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
    assert_eq!(asterion_fmt::format(tidy).unwrap(), tidy);
}

// [EXP-54], [ARC-24]
#[test]
fn an_assignment_with_an_operator_looks_like_one_without() {
    let code = "fn f() -> Unit {\n a.b+=1\n  c [ i ]  *=\n  2+3\n}\n";
    let tidy = "fn f() -> Unit {\n  a.b += 1\n  c[i] *= 2 + 3\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
    let long = format!(
        "fn f() -> Unit {{\n  total += {}(first, second)\n}}\n",
        "n".repeat(90)
    );
    let plain = asterion_fmt::format(&long.replace("+=", "=")).unwrap();
    let written = asterion_fmt::format(&long).unwrap();
    assert_eq!(written, plain.replacen("total =", "total +=", 1));
}

// [EXP-53], [ARC-24]
#[test]
fn a_let_with_else_is_on_one_line_if_it_fits() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    let short = "fn f() -> Unit {\n  let Some(user) = find(id) else { return None }\n  user\n}\n";
    let written = "fn f() -> Unit {\n let   Some( user )=find(id)\n  else{return None}\n user }\n";
    assert_eq!(tidy(written), short);
    assert_eq!(tidy(short), short);
    let name = "n".repeat(50);
    let long = format!(
        "fn f() -> Unit {{\n  let Some({name}) = find(identifier) else {{ return None }}\n}}\n"
    );
    let broken = format!(
        "fn f() -> Unit {{\n  let Some({name}) = find(identifier) else {{\n    return None\n  }}\n}}\n"
    );
    assert_eq!(tidy(&long), broken);
    assert_eq!(tidy(&broken), broken);
    let several =
        "fn f() -> Unit {\n  let [a, b] = parts else {\n    log()\n    return None\n  }\n}\n";
    assert_eq!(tidy(several), several);
}

// [EXP-19]
#[test]
fn the_type_in_a_for_looks_like_that_of_a_let() {
    let code = "fn f() -> Unit {\n for ( a,b ) :( i32,String )  in pairs{ g(a) }\n}\n";
    let tidy = "fn f() -> Unit {\n  for (a, b): (i32, String) in pairs { g(a) }\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
}

#[test]
fn code_with_errors_is_left_alone() {
    let result = asterion_fmt::format("fn f( -> Unit { }");
    assert!(matches!(result, Err(FormatError::Syntax(errors)) if !errors.is_empty()));
}

// [LEX-26]
#[test]
fn a_sign_that_turns_text_around_is_not_taken_out_in_silence() {
    let result = asterion_fmt::format("// a \u{202e} b\nfn f() -> Unit { }\n");
    assert!(matches!(result, Err(FormatError::Syntax(errors)) if errors.len() == 1));
}

#[test]
fn empty_files_stay_empty() {
    assert_eq!(asterion_fmt::format("").unwrap(), "");
    assert_eq!(asterion_fmt::format("\n\n").unwrap(), "");
}

// [EXP-26]
#[test]
fn a_closure_has_no_space_after_fn() {
    let code =
        "fn f() -> fn(i32) -> i32 { fn  ( a ,)a+1 }\nlet g: fn() -> i32 = fn ( ) -> i32 { 1 }\n";
    let tidy =
        "fn f() -> fn(i32) -> i32 { fn(a) a + 1 }\n\nlet g: fn() -> i32 = fn() -> i32 { 1 }\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
}

// [EXP-49]
#[test]
fn nothing_follows_the_rest_of_a_list() {
    let code = "fn f(a: List[i32]) -> List[i32] {\n  let [ b,.. c , ]=a\n  [b,b, .. c,]\n}\n";
    let tidy = "fn f(a: List[i32]) -> List[i32] {\n  let [b, ..c] = a\n  [b, b, ..c]\n}\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);

    let long = format!("let a: List[i32] = [\n  {},\n  ..b\n]\n", "1".repeat(95));
    assert_eq!(asterion_fmt::format(&long).unwrap(), long);
}

// [EXP-23]
#[test]
fn an_update_keeps_fields_without_values() {
    let code = "fn f(p: P, x: i32, y: i32) -> P { {  p with x ,y:y+1,\n  z } }\n";
    let kept = "fn f(p: P, x: i32, y: i32) -> P { { p with x, y: y + 1, z } }\n";
    assert_eq!(tidy(code), kept);
    let long = format!(
        "fn f(p: P) -> P {{\n  {{ p with {}, x }}\n}}\n",
        "a".repeat(90)
    );
    let broken = format!(
        "fn f(p: P) -> P {{\n  {{ p with\n    {},\n    x,\n  }}\n}}\n",
        "a".repeat(90)
    );
    assert_eq!(tidy(&long), broken);
}

// [MOD-08]
#[test]
fn the_names_of_an_import_follow_with() {
    let format = |text: &str| asterion_fmt::format(text).unwrap();
    assert_eq!(
        format("import  domain/order   as o with  Order,confirm\n"),
        "import domain/order as o with Order, confirm\n"
    );
    assert_eq!(
        format("import domain/order\n  with Order,\n  confirm\n"),
        "import domain/order with Order, confirm\n"
    );
    let long = "import ui/html with Html, button, class, disabled, div, h1, h2, li, on_click, \
                paragraph, text, ul, more\n";
    let wrapped = "import ui/html with\n  Html, button, class, disabled, div, h1, h2, li, more, \
                   on_click, paragraph, text, ul\n";
    assert_eq!(format(long), wrapped);
    assert_eq!(format(wrapped), wrapped);
    let commented = "import ui/html with\n  // the page\n  Html,\n  button // a button\n";
    assert_eq!(format(commented), commented);
}

fn tidy(code: &str) -> String {
    let formatted = asterion_fmt::format(code).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    formatted
}

// [ARC-24]
#[test]
fn effects_that_do_not_fit_fill_the_next_lines() {
    let effects = "Env, Console, Clock, Files, Http, HttpServer, Async, Fail[String], Fail[FileError], \
                   Fail[HttpError]";
    let code = format!("fn main() -> Unit does {effects} {{\n  run()\n}}\n");
    let filled = "fn main() -> Unit\n  does Env, Console, Clock, Files, Http, HttpServer, Async, \
                  Fail[String], Fail[FileError],\n    Fail[HttpError]\n{\n  run()\n}\n";
    assert_eq!(tidy(&code), filled);
    let short = "fn main() -> Unit does Env, Fail[FileError], Fail[HttpError] { run() }\n";
    assert_eq!(tidy(short), short);
}

// [ARC-24]
#[test]
fn a_long_signature_puts_each_parameter_on_a_line() {
    let code = "fn with_items[T, E](first_item: Array[Item], body: fn() -> T does (Http, E)) -> \
                Option[T] does (Async, E) {\n  body()\n}\n";
    let written = "fn with_items[T, E](\n  first_item: Array[Item],\n  body: fn() -> T does (Http, \
                   E),\n) -> Option[T] does (Async, E) {\n  body()\n}\n";
    assert_eq!(tidy(code), written);
    assert_eq!(tidy(written), written);
    // The brackets in the type of the result break only after the parameters.
    let code = "fn position_from[T, E](items: List[T], condition: fn(T) -> Bool does E, start_index: \
                usize) -> Option[usize] does E { f() }\n";
    let broken = "fn position_from[T, E](\n  items: List[T],\n  condition: fn(T) -> Bool does E,\n  \
                  start_index: usize,\n) -> Option[usize] does E {\n  f()\n}\n";
    assert_eq!(tidy(code), broken);
}

// [ARC-24]
#[test]
fn effects_hang_when_the_closing_line_is_too_long() {
    let effects = "Env, Console, Clock, Files, Http, HttpServer, Async, Fail[String], Fail[FileError], Fail[HttpError]";
    let effects_first = effects.trim_end_matches(", Fail[HttpError]");
    let code = format!(
        "fn serve_all_of_them(first_item: Array[Item], second_item: Array[Item]) -> Unit does {effects} {{ f() }}\n"
    );
    let hung = format!(
        "fn serve_all_of_them(\n  first_item: Array[Item],\n  second_item: Array[Item],\n) -> Unit\n  does {effects_first},\n    Fail[HttpError]\n{{\n  f()\n}}\n"
    );
    assert_eq!(tidy(&code), hung);
}

// [ARC-24]
#[test]
fn calls_are_on_one_line_when_they_fit() {
    let one_line = "let list: Response = routes.route(http.request(Get, \"/notes\"))\n";
    // Written on several lines, for example before a rename made it shorter.
    let spread =
        "let list: Response = routes.route(\n  http.request(\n    Get,\n    \"/notes\",\n  ),\n)\n";
    assert_eq!(tidy(spread), one_line);
    let inner = "let list: Response = routes.route(http.request(\n  Get, \"/notes\"))\n";
    assert_eq!(tidy(inner), one_line);
    let commas = "let list: Response = routes.route(http.request(Get, \"/notes\",),)\n";
    assert_eq!(tidy(commas), one_line);
    let params = "fn f(\n  a: i32,\n  b: i32,\n) -> i32 { a }\n";
    assert_eq!(tidy(params), "fn f(a: i32, b: i32) -> i32 { a }\n");
    // Data written on several lines stays there.
    let data = "let a: Array[i32] = [\n  1,\n  2,\n]\n\nlet p: P = P {\n  x: 1,\n  y: 2,\n}\n";
    assert_eq!(tidy(data), data);
}

// [ARC-24]
#[test]
fn the_last_argument_hugs_the_call_only_if_the_others_fit() {
    let code = "fn g() -> Unit {\n  let failed: Result[Unit, HttpError] = http.with_stream(\
                http.request(Get, \"https://example.test/parts\"), fn(stream) {\n    \
                stream.status()\n    done()\n  })\n}\n";
    let broken = "fn g() -> Unit {\n  let failed: Result[Unit, HttpError] = http.with_stream(\n    \
                  http.request(Get, \"https://example.test/parts\"),\n    fn(stream) {\n      \
                  stream.status()\n      done()\n    },\n  )\n}\n";
    assert_eq!(tidy(code), broken);
    let hugged = "fn g() -> Unit {\n  Async.scope(fn(s) {\n    s.spawn(fn() work(1))\n    \
                  s.join_everything()\n  })\n}\n";
    assert_eq!(tidy(hugged), hugged);
}

// [ARC-24]
#[test]
fn a_value_moves_to_the_next_line_before_its_type_breaks() {
    let code = "let result: Result[Map[String, Map[String, Array[i32]]], json.DecodeError] = \
                json.decode_text_of_an_answer(text)\n";
    let moved = "let result: Result[Map[String, Map[String, Array[i32]]], json.DecodeError] =\n  \
                 json.decode_text_of_an_answer(text)\n";
    assert_eq!(tidy(code), moved);
}

// [EFF-18]
#[test]
fn a_question_mark_stays_at_its_call() {
    let tidy_code = "\
fn f(path: String) -> Array[String] does Files, Fail[String] {
  let names = Files.read_text(path)?
    .lines()
    .filter(fn(line) !line.is_empty())?
    .map(fn(line) purchase(line)?)?
    .sort_by_key(fn(one) one.name)?
  database.transaction { save(names)? }?

  send(
    first_of_all_the_orders_of(customer),
    since_the_beginning_of_the_year,
    limits_of_the_shop,
  )?

  names
}
";
    let one_line = tidy_code.replace("\n    .", ".").replace("(\n    ", "(");
    assert_eq!(tidy(&one_line), tidy_code);
    assert_eq!(tidy(tidy_code), tidy_code);
}

// [EXP-50]
#[test]
fn a_block_after_a_call_keeps_its_form() {
    let code = "fn f() -> Unit {\n  div{text(\"a\")}\n  alone( lock ){ a() }\n  run(lock,fn(){ a() })\n}\n";
    let tidy_code = "fn f() -> Unit {\n  div { text(\"a\") }\n  alone(lock) { a() }\n  run(lock, fn() { a() })\n}\n";
    assert_eq!(tidy(code), tidy_code);
    let lines = "fn f() -> Unit {\n  div {\n    class(\"x\")\n    h2 { text(\"a\") }\n  }\n}\n";
    assert_eq!(tidy(lines), lines);
    // Long arguments break, and the block stays after them.
    let long = format!(
        "fn f() -> Unit {{\n  section(\"{}\", \"{}\") {{ a() }}\n}}\n",
        "a".repeat(50),
        "b".repeat(50)
    );
    let broken = format!(
        "fn f() -> Unit {{\n  section(\n    \"{}\",\n    \"{}\",\n  ) {{ a() }}\n}}\n",
        "a".repeat(50),
        "b".repeat(50)
    );
    assert_eq!(tidy(&long), broken);
    assert_eq!(tidy(&broken), broken);
}

// [EXP-51]
#[test]
fn with_keeps_its_form() {
    let code = "fn f() -> i32 {\n  with   x ,y:i32=   pair( 1,2 )\n  with run\n  x\n}\n";
    let flat = "fn f() -> i32 {\n  with x, y: i32 = pair(1, 2)\n  with run\n  x\n}\n";
    assert_eq!(tidy(code), flat);
    assert_eq!(tidy(flat), flat);
    // The nested form stays nested.
    let nested = "fn f() -> i32 {\n  run {\n    pair(1, 2, fn(x, y) { x })\n  }\n}\n";
    assert_eq!(tidy(nested), nested);
}

// [ARC-24], [EXP-26]
#[test]
fn a_function_keeps_the_form_of_its_body() {
    let tidy = |code: &str| asterion_fmt::format(code).unwrap();
    // Each form stays as it is written.
    let short = "fn double(x: i32) -> i32 = x * 2\n";
    assert_eq!(tidy("fn  double( x : i32 )->i32=x*2\n"), short);
    assert_eq!(tidy("fn double(x: i32) -> i32 =\n  x * 2\n"), short);
    let block = "fn double(x: i32) -> i32 { x * 2 }\n";
    assert_eq!(tidy(block), block);
    let member = "trait A {\n  fn a(self) -> i32\n  fn b(self) -> i32 = self.a() + 1\n}\n";
    assert_eq!(tidy(member), member);
    // A block after `=` loses the `=`, but a record update keeps it.
    assert_eq!(tidy("fn one() -> i32 = { 1 }\n"), "fn one() -> i32 { 1 }\n");
    let update = "fn a(x: A) -> A = { x with a: 1 }\n";
    assert_eq!(tidy(update), update);
    // An expression that does not fit after the signature goes on the next line.
    let product = format!("{} * {}", "a".repeat(40), "b".repeat(40));
    let long = format!("fn f(a: i32) -> i32 = {product}\n");
    assert_eq!(tidy(&long), format!("fn f(a: i32) -> i32 =\n  {product}\n"));
    // If it does not fit there either, it breaks where it is, as other code does.
    let sum = [
        "a".repeat(30),
        "b".repeat(30),
        "c".repeat(30),
        "d".repeat(30),
    ]
    .join(" + ");
    let broken = format!(
        "fn f(a: i32) -> i32 = {}\n  + {}\n  + {}\n  + {}\n",
        "a".repeat(30),
        "b".repeat(30),
        "c".repeat(30),
        "d".repeat(30)
    );
    assert_eq!(tidy(&format!("fn f(a: i32) -> i32 = {sum}\n")), broken);
    let matched = "fn sign(x: i32) -> String = match x {\n  0 => \"zero\"\n  _ => \"other\"\n}\n";
    assert_eq!(
        tidy(
            "fn sign(x: i32) -> String =\n  match x {\n    0 => \"zero\"\n    _ => \"other\"\n  }\n"
        ),
        matched
    );
    assert_eq!(tidy(matched), matched);
    for code in [short, block, member, &long, &broken, matched] {
        assert_eq!(tidy(&tidy(code)), tidy(code));
    }
}

// [PRG-20]
#[test]
fn an_effect_keeps_deriving_remote() {
    let code = "pub effect Notes{\n  fn list( query:String )->Array[String]\n}deriving( Remote )\n";
    let tidy =
        "pub effect Notes {\n  fn list(query: String) -> Array[String]\n} deriving (Remote)\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
    assert_eq!(asterion_fmt::format(tidy).unwrap(), tidy);
}

// [ARC-24]
#[test]
fn a_separator_on_its_own_line_does_not_make_a_blank_line() {
    let code = "let a = [\n  1\n  ,\n  2\n]\n";
    let tidy = "let a = [\n  1,\n  2,\n]\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
    assert_eq!(asterion_fmt::format(tidy).unwrap(), tidy);
}

// [ARC-24]
#[test]
fn a_line_break_after_the_equals_of_a_type_does_not_split_its_variants() {
    let one_line = "type A = B | C\n";
    assert_eq!(
        asterion_fmt::format("type A =\n  B | C\n").unwrap(),
        one_line
    );
    assert_eq!(asterion_fmt::format(one_line).unwrap(), one_line);
}

// [ARC-24]
#[test]
fn a_blank_line_between_arguments_stays_whatever_the_last_one_is() {
    let text = "fn f() -> Unit {\n  let y = a.b(a)?.c.d(f(a,\n\n\n{ a with x: a})).e()\n}\n";
    let once = asterion_fmt::format(text).unwrap();
    assert!(once.contains("a,\n\n"), "{once}");
    assert_eq!(asterion_fmt::format(&once).unwrap(), once);
}

// [ARC-24]
#[test]
fn a_blank_line_keeps_a_block_and_an_array_on_several_lines() {
    let block = "fn f() -> Unit { a()\n\n  b() }\n";
    let block_tidy = "fn f() -> Unit {\n  a()\n\n  b()\n}\n";
    assert_eq!(asterion_fmt::format(block).unwrap(), block_tidy);
    assert_eq!(asterion_fmt::format(block_tidy).unwrap(), block_tidy);
    let array = "let a = [1,\n\n  2]\n";
    let array_tidy = "let a = [\n  1,\n\n  2,\n]\n";
    assert_eq!(asterion_fmt::format(array).unwrap(), array_tidy);
    assert_eq!(asterion_fmt::format(array_tidy).unwrap(), array_tidy);
}

// [ARC-24]
#[test]
fn a_field_access_stays_with_the_value_while_a_call_may_start_a_line() {
    let field = "let a = x\n  .field\n";
    assert_eq!(asterion_fmt::format(field).unwrap(), "let a = x.field\n");
    let call = "let a = x\n  .f()\n";
    assert_eq!(asterion_fmt::format(call).unwrap(), call);
}

// [ARC-24]
#[test]
fn a_doc_comment_does_not_make_a_sum_type_take_several_lines() {
    let several = "/// About A.\ntype A = B | C\n";
    assert_eq!(asterion_fmt::format(several).unwrap(), several);
    let one = "/// About A.\ntype A = | B\n";
    assert_eq!(asterion_fmt::format(one).unwrap(), one);
}

// [PRG-21]
#[test]
fn the_operations_that_only_read_have_a_space_after_each_comma() {
    let code = "pub effect Notes{\n  fn list( query:String )->Array[String]\n  fn stats()->i32\n}\
                deriving( Remote( list ,stats ) )\n";
    let tidy = "pub effect Notes {\n  fn list(query: String) -> Array[String]\n  fn stats() -> i32\n} \
                deriving (Remote(list, stats))\n";
    assert_eq!(asterion_fmt::format(code).unwrap(), tidy);
    assert_eq!(asterion_fmt::format(tidy).unwrap(), tidy);
}
