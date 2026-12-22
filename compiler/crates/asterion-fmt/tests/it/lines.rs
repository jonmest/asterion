//! Which code goes on several lines, and how it stands there.

/// Formats code, and checks that a second time changes nothing.
fn tidy(code: &str) -> String {
    let formatted = asterion_fmt::format(code).unwrap();
    assert_eq!(asterion_fmt::format(&formatted).unwrap(), formatted);
    formatted
}

/// Checks code that is formatted already.
#[track_caller]
fn stays(code: &str) {
    assert_eq!(tidy(code), code);
}

// [ARC-24]
#[test]
fn several_elements_are_on_one_line_only_if_they_are_short() {
    let short =
        "let a = [route.get(\"/orders\", list), route.post(\"/orders\", fn(it) place(it))]\n";
    stays(short);
    let long =
        "let a = [route.get(\"/orders/open\", list), route.post(\"/orders\", fn(it) place(it))]\n";
    let lines = "let a = [\n  route.get(\"/orders/open\", list),\n  \
                 route.post(\"/orders\", fn(it) place(it)),\n]\n";
    assert_eq!(tidy(long), lines);
    // The same length is no reason to break what has only one element.
    stays(
        "let a = placed(orders.first_with_the_number(number).unwrap_or(the_order_of_yesterday))\n",
    );
}

// [ARC-24]
#[test]
fn a_block_is_on_one_line_only_if_it_is_short_with_what_is_before_it() {
    stays("fn name(field: Field) -> String { field.name }\n");
    let long = "fn name_of_the_field(field: local Field) -> String { field.name.to_upper() }\n";
    let lines =
        "fn name_of_the_field(field: local Field) -> String {\n  field.name.to_upper()\n}\n";
    assert_eq!(tidy(long), lines);
    let guard = "fn f() {\n  if number > most_of_them() { http.refuse(413, \"at most 10 of them, please\") }\n}\n";
    let guard_lines = "fn f() {\n  if number > most_of_them() {\n    http.refuse(413, \"at most 10 of them, please\")\n  }\n}\n";
    assert_eq!(tidy(guard), guard_lines);
    stays("fn f() {\n  if number > most_of_them() { return None }\n}\n");
    let each = "fn f() {\n  for order in all_of_the_orders { print_line(\"${order.id}: ${order.name}\") }\n}\n";
    let each_lines = "fn f() {\n  for order in all_of_the_orders {\n    print_line(\"${order.id}: ${order.name}\")\n  }\n}\n";
    assert_eq!(tidy(each), each_lines);
}

// [ARC-24]
#[test]
fn several_statements_and_arms_are_never_on_one_line() {
    assert_eq!(
        tidy("fn f() -> i32 { let a = 1; a }\n"),
        "fn f() -> i32 {\n  let a = 1\n  a\n}\n"
    );
    assert_eq!(
        tidy("fn f() = match a { A => 1, B => 2 }\n"),
        "fn f() = match a {\n  A => 1\n  B => 2\n}\n"
    );
    assert_eq!(
        tidy("effect E { fn a() -> i32; fn b() -> i32 }\n"),
        "effect E {\n  fn a() -> i32\n  fn b() -> i32\n}\n"
    );
    stays("effect E { fn a() -> i32 }\n");
}

// [ARC-24]
#[test]
fn the_only_argument_stays_with_the_call() {
    let long = "fn f() {\n  save(snapshot_of(all_of_the_books, all_of_the_orders, all_of_the_trades, the_next_order))\n}\n";
    let lines = "fn f() {\n  save(snapshot_of(\n    all_of_the_books,\n    all_of_the_orders,\n    \
                 all_of_the_trades,\n    the_next_order,\n  ))\n}\n";
    assert_eq!(tidy(long), lines);
    let text = "a".repeat(100);
    stays(&format!("fn f() {{\n  Fail.raise(\"{text}\")\n}}\n"));
    let nested = "let a = [Entry { level: Info, message: \"an order was placed\", fields, time, number: 12 }]\n";
    let nested_lines = "let a = [Entry {\n  level: Info,\n  message: \"an order was placed\",\n  \
                        fields,\n  time,\n  number: 12,\n}]\n";
    assert_eq!(tidy(nested), nested_lines);
    // One element does not need lines of its own, however it was written.
    assert_eq!(tidy("let a = [\n  1,\n]\n"), "let a = [1]\n");
}

// [ARC-24]
#[test]
fn a_function_at_the_end_does_not_count_for_the_length() {
    let end = "fn(sum, line) sum + shop.times(line.product.price, line.count)";
    stays(&format!("fn f() {{\n  lines.fold(no_money, {end})\n}}\n"));
    let long = format!("fn f() {{\n  lines.fold(there_was_no_money_at_the_start, {end})\n}}\n");
    let lines = format!(
        "fn f() {{\n  lines.fold(\n    there_was_no_money_at_the_start,\n    {end},\n  )\n}}\n"
    );
    assert_eq!(tidy(&long), lines);
}

// [ARC-24]
#[test]
fn a_list_before_a_block_does_not_share_its_lines() {
    let code = "fn f() {\n  span(\"place the order\", [field(\"lines\", order.lines), \
                field(\"customer\", customer), a]) { place(order) }\n}\n";
    let lines = "fn f() {\n  span(\n    \"place the order\",\n    \
                 [field(\"lines\", order.lines), field(\"customer\", customer), a],\n  ) { \
                 place(order) }\n}\n";
    assert_eq!(tidy(code), lines);
}

// [ARC-24]
#[test]
fn a_list_on_several_lines_starts_after_the_operator() {
    let code = "fn f() {\n  assert(\n    events\n      == [\n        \"send 1\",\n        \"got 1\",\n      ],\n  )\n}\n";
    let lines = "fn f() {\n  assert(events == [\n    \"send 1\",\n    \"got 1\",\n  ])\n}\n";
    assert_eq!(tidy(code), lines);
    // One that fits on its own line stays whole.
    let name = "e".repeat(80);
    stays(&format!(
        "fn f() {{\n  assert(\n    {name}\n      == [\"send 1\", \"got 1\"],\n  )\n}}\n"
    ));
}

// [ARC-24]
#[test]
fn an_array_with_one_call_stays_whole_if_it_can() {
    let end = "[route.all(fn(request) logged(request, clearing_answer(request), \"clearing\"))]";
    stays(&format!(
        "fn f() {{\n  http.serve(\n    clearing_address(),\n    {end},\n  )\n}}\n"
    ));
    let short =
        "fn f() {\n  serve(address(), [all(fn(request) log_request(page_folder, request))])\n}\n";
    stays(short);
    // A pattern stays with its brackets, however long the arm is.
    let text = "a".repeat(100);
    stays(&format!(
        "fn f() {{\n  match a {{\n    Some(level) => push(\"{text}\")\n    None => b\n  }}\n}}\n"
    ));
}

// [ARC-24], [EXP-23]
#[test]
fn the_fields_of_an_update_stand_under_the_record() {
    let code = "fn f() {\n  {\n    order with\n      total: 5,\n      paid: true,\n  }\n}\n";
    let lines = "fn f() {\n  { order with\n    total: 5,\n    paid: true,\n  }\n}\n";
    assert_eq!(tidy(code), lines);
    assert_eq!(
        tidy("let a = {\n  order with paid: true }\n"),
        "let a = { order with paid: true }\n"
    );
}

// [ARC-24]
#[test]
fn the_steps_of_a_pipeline_stand_under_its_start() {
    let after_list = "fn f() {\n  [\n    a,\n    b,\n  ]\n    |> around(fn() { c })\n}\n";
    let lines = "fn f() {\n  [\n    a,\n    b,\n  ]\n  |> around(fn() { c })\n}\n";
    assert_eq!(tidy(after_list), lines);
    let value = "fn f() {\n  let x = orders(a)\n    |> sorted\n    |> first(1)\n  x\n}\n";
    let value_lines =
        "fn f() {\n  let x =\n    orders(a)\n    |> sorted\n    |> first(1)\n  x\n}\n";
    assert_eq!(tidy(value), value_lines);
    stays("fn f() = a |> b |> c\n");
    // A single step can start on the line of the value.
    stays("let a = orders(1) |> around(fn(request, next) {\n  log(request)\n  next()\n})\n");
    let start = "o".repeat(60);
    let long = format!(
        "let a = {start}(1) |> route.around_all_of(fn(request, next, another) {{\n  next()\n  1\n}})\n"
    );
    let long_lines = format!(
        "let a =\n  {start}(1)\n  |> route.around_all_of(fn(request, next, another) {{\n    next()\n    1\n  }})\n"
    );
    assert_eq!(tidy(&long), long_lines);
}

// [ARC-24]
#[test]
fn a_call_after_a_closing_bracket_stands_under_it() {
    stays("fn f() {\n  request\n    .header(a)\n    .send()\n}\n");
    stays("fn f() {\n  [\n    a,\n    b,\n  ]\n  .concat(c)\n  .first()\n}\n");
}

// [ARC-24]
#[test]
fn the_function_of_a_module_stays_with_its_name() {
    let code =
        "import std/crypto\n\nlet key = crypto\n  .key_from_text(text)\n  .or_fail(\"no key\")\n";
    let lines =
        "import std/crypto\n\nlet key = crypto.key_from_text(text)\n  .or_fail(\"no key\")\n";
    assert_eq!(tidy(code), lines);
    // `order` is a value.
    stays("import std/crypto\n\nlet key = order\n  .key(text)\n  .or_fail(\"no key\")\n");
    stays("import std/crypto as c\n\nlet key = c.key_from_text(text)\n  .or_fail(\"no key\")\n");
}

// [ARC-24]
#[test]
fn a_chain_of_two_calls_breaks_at_its_end_or_between_the_calls() {
    let text = "b".repeat(60);
    let code =
        format!("fn f() {{\n  added([invalid(\"input\", \"not a note\")]).shows(\"{text}\")\n}}\n");
    let lines = format!(
        "fn f() {{\n  added([invalid(\"input\", \"not a note\")])\n    .shows(\"{text}\")\n}}\n"
    );
    assert_eq!(tidy(&code), lines);
    stays(
        "fn f() {\n  orders.sorted(1).map(fn(order) {\n    print(order)\n    order.id\n  })\n}\n",
    );
}

// [ARC-24]
#[test]
fn deriving_follows_the_fields_and_stands_under_the_variants() {
    let record = "type A = { a: i32 }\n  deriving (Eq)\n";
    assert_eq!(tidy(record), "type A = { a: i32 } deriving (Eq)\n");
    let fields = "type A = {\n  a: i32,\n  b: i32,\n}\n  deriving (Eq)\n";
    let fields_tidy = "type A = {\n  a: i32,\n  b: i32,\n} deriving (Eq)\n";
    assert_eq!(tidy(fields), fields_tidy);
    let long = "type Account = { name: String, password: Option[String], person: String } \
                deriving (Eq, Debug, Codec)\n";
    let long_tidy = "type Account = {\n  name: String,\n  password: Option[String],\n  \
                     person: String,\n} deriving (Eq, Debug, Codec)\n";
    assert_eq!(tidy(long), long_tidy);
    stays("type A =\n  | B\n  | C\n  deriving (Eq)\n");
    assert_eq!(
        tidy("type A = B | C\n  deriving (Eq)\n"),
        "type A = B | C deriving (Eq)\n"
    );
}
