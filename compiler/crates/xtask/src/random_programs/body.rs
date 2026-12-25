//! The body of `main` of a random program.

use std::fmt::Write as _;

use super::expr::{self, Ctx, Env, Sig};
use super::features::Features;
use super::folds;
use super::functions::{FunctionDecl, FunctionKind};
use super::numbers::{self, Random};
use super::types::{Decls, Field, Type};

#[derive(Clone, Copy)]
enum Printing {
    Text,
    Debug,
}

struct Main<'program> {
    rng: &'program mut Random,
    features: Features,
    decls: &'program Decls,
    functions: &'program [FunctionDecl],
    callables: Vec<Sig>,
    env: Env,
    text: String,
    /// Functions that only `main` calls.
    declared: String,
    count: usize,
}

/// The functions that only `main` calls, and the statements of `main`.
pub(crate) fn body(
    rng: &mut Random,
    features: Features,
    decls: &Decls,
    functions: &[FunctionDecl],
) -> (String, String) {
    let callables = functions
        .iter()
        .filter_map(FunctionDecl::plain_sig)
        .collect();
    let mut main = Main {
        rng,
        features,
        decls,
        functions,
        callables,
        env: Env::new(),
        text: String::new(),
        declared: String::new(),
        count: 0,
    };
    main.scalars();
    if features.records_and_sums() {
        main.types();
    }
    if features.closures_and_loops() {
        main.closure_and_loop();
    }
    main.calls();
    if features.lists_and_arrays() {
        main.collections();
    }
    if features.options_and_fail() {
        main.options_and_results();
    }
    (main.declared, main.text)
}

impl Main<'_> {
    fn expr(&mut self, ty: Type, depth: u32) -> String {
        let mut ctx = Ctx::new(self.rng, self.features, self.decls, &self.callables);
        expr::value(&mut ctx, &self.env, ty, depth)
    }

    fn closure(&mut self, ty: Type, depth: u32) -> String {
        let mut ctx = Ctx::new(self.rng, self.features, self.decls, &self.callables);
        expr::closure_value(&mut ctx, &self.env, ty, depth)
    }

    fn closure_argument(&mut self, ty: Type, depth: u32) -> String {
        let mut ctx = Ctx::new(self.rng, self.features, self.decls, &self.callables);
        expr::closure_literal(&mut ctx, &self.env, ty, depth)
    }

    fn sum_construct(&mut self, index: usize, depth: u32) -> String {
        let mut ctx = Ctx::new(self.rng, self.features, self.decls, &self.callables);
        expr::sum_value(&mut ctx, &self.env, index, depth)
    }

    fn sum_match(&mut self, variable: &str, index: usize) -> String {
        let mut ctx = Ctx::new(self.rng, self.features, self.decls, &self.callables);
        expr::match_sum_text(&mut ctx, variable, index)
    }

    fn add_typed(&mut self, type_text: &str, printing: Printing, expression: &str) -> String {
        let name = format!("v{}", self.count);
        self.count += 1;
        writeln!(self.text, "  let {name}: {type_text} = {expression}").ok();
        let print = match printing {
            Printing::Text => format!("Console.print_line(\"{name}=${{{name}}}\")"),
            Printing::Debug => format!("Console.print_line(\"{name}=${{{name}.debug()}}\")"),
        };
        writeln!(self.text, "  {print}").ok();
        name
    }

    fn add_value(&mut self, ty: Type, expression: &str) -> String {
        let type_text = self.decls.type_text(ty);
        let printing = if ty.is_scalar() {
            Printing::Text
        } else {
            Printing::Debug
        };
        let name = self.add_typed(&type_text, printing, expression);
        self.env.add(ty, &name);
        name
    }

    fn random_scalar(&mut self) -> Type {
        let at = usize::try_from(self.rng.below(5)).unwrap_or(0);
        Type::SCALARS.get(at).copied().unwrap_or(Type::I32)
    }

    fn scalars(&mut self) {
        for ty in Type::SCALARS {
            let expression = self.expr(ty, 2);
            self.add_value(ty, &expression);
        }
        let extra = 1 + usize::try_from(self.rng.below(2)).unwrap_or(0);
        for _ in 0..extra {
            let ty = self.random_scalar();
            let expression = self.expr(ty, 2);
            self.add_value(ty, &expression);
        }
        let cond = self.expr(Type::Bool, 1);
        let yes = self.expr(Type::I32, 1);
        let no = self.expr(Type::I32, 1);
        let chosen = format!("if {cond} {{ {yes} }} else {{ {no} }}");
        self.add_value(Type::I32, &chosen);
    }

    fn types(&mut self) {
        let records = self.decls.records.len();
        for index in 0..records {
            self.record(index);
        }
        let sums = self.decls.sums.len();
        for index in 0..sums {
            self.sum(index);
        }
    }

    fn record(&mut self, index: usize) {
        let Some(record) = self.decls.records.get(index) else {
            return;
        };
        let name = record.name.clone();
        let fields: Vec<Field> = record.fields.clone();
        let mut parts = Vec::new();
        for field in &fields {
            let value = self.expr(field.ty, 1);
            parts.push(format!("{}: {value}", field.name));
        }
        let made = format!("{name} {{ {} }}", parts.join(", "));
        let made_var = self.add_value(Type::Record(index), &made);
        let at =
            usize::try_from(self.rng.below(u64::try_from(fields.len()).unwrap_or(1))).unwrap_or(0);
        let Some(field) = fields.get(at) else {
            return;
        };
        let new_value = self.expr(field.ty, 1);
        let updated = format!("{{ {made_var} with {}: {new_value} }}", field.name);
        let updated_var = self.add_value(Type::Record(index), &updated);
        let read_at =
            usize::try_from(self.rng.below(u64::try_from(fields.len()).unwrap_or(1))).unwrap_or(0);
        if let Some(read) = fields.get(read_at) {
            let access = format!("{updated_var}.{}", read.name);
            self.add_value(read.ty, &access);
        }
    }

    fn sum(&mut self, index: usize) {
        let made = self.sum_construct(index, 1);
        let made_var = self.add_value(Type::Sum(index), &made);
        let described = self.sum_match(&made_var, index);
        self.add_value(Type::String, &described);
    }

    fn closure_and_loop(&mut self) {
        let ty = self.random_scalar();
        let closure = self.closure(ty, 1);
        self.add_value(ty, &closure);
        self.while_loop();
    }

    fn while_loop(&mut self) {
        let start = self.rng.range(-3, 3);
        let limit = self.rng.range(2, 7);
        let factor = self.rng.range(1, 3);
        let add = self.rng.range(-3, 3);
        let tag = self.count;
        self.count += 1;
        let total = format!("v{tag}_total");
        let step = format!("v{tag}_step");
        let text = format!(
            "  let mut {total}: i32 = {start}\n\
             \x20 let mut {step}: i32 = 0\n\
             \x20 while {step} < {limit} {{\n\
             \x20   {total} += {step} * {factor} + {add}\n\
             \x20   {step} += 1\n\
             \x20   Console.print_line(\"loop{tag} step=${{{step}}} total=${{{total}}}\")\n\
             \x20 }}\n\
             \x20 Console.print_line(\"loop{tag} end=${{{step}}} ${{{total}}}\")\n"
        );
        self.text.push_str(&text);
    }

    fn calls(&mut self) {
        let functions: Vec<FunctionDecl> = self.functions.to_vec();
        for function in &functions {
            self.call(function);
        }
    }

    fn call(&mut self, function: &FunctionDecl) {
        match &function.kind {
            FunctionKind::Plain => {
                let mut args = Vec::new();
                for param in &function.params {
                    args.push(self.expr(param.ty, 2));
                }
                let call = format!("{}({})", function.name, args.join(", "));
                self.add_value(function.return_ty, &call);
            }
            FunctionKind::HigherOrder(ty) => {
                let value = self.expr(*ty, 2);
                let closure = self.closure_argument(*ty, 1);
                let call = format!("{}({value}, {closure})", function.name);
                self.add_value(*ty, &call);
            }
            FunctionKind::GenericDisplay => {
                let ty = self.random_scalar();
                let value = self.expr(ty, 2);
                let call = format!("{}({value})", function.name);
                self.add_value(Type::String, &call);
            }
            FunctionKind::GenericEq => {
                let ty = self.random_scalar();
                let left = self.expr(ty, 2);
                let right = self.expr(ty, 2);
                let call = format!("{}({left}, {right})", function.name);
                self.add_value(Type::Bool, &call);
            }
        }
    }

    fn collections(&mut self) {
        let array = self.array_values();
        let array_var = self.add_typed("Array[i32]", Printing::Debug, &array);
        self.array_functions(&array_var);
        let list = self.array_values();
        let list_var = self.add_typed("List[i32]", Printing::Debug, &list);
        self.array_functions(&list_var);
        self.map_functions(&array_var);
        self.for_loops(&array_var, &list_var);
        for source in [&array_var, &list_var, &array_var] {
            let text = folds::fold(self.rng, source, self.count);
            self.count += 1;
            self.text.push_str(&text);
        }
        for _ in 0..2 {
            let (function, text) = folds::rounds(self.rng, self.count);
            self.count += 1;
            self.declared.push_str(&function);
            self.text.push_str(&text);
        }
    }

    fn array_values(&mut self) -> String {
        let count = 2 + usize::try_from(self.rng.below(4)).unwrap_or(0);
        let mut parts = Vec::new();
        for _ in 0..count {
            parts.push(format!("{}", self.rng.range(-6, 6)));
        }
        format!("[{}]", parts.join(", "))
    }

    /// Functions that arrays and lists have.
    fn array_functions(&mut self, array: &str) {
        let len = format!("{array}.len()");
        self.add_typed("usize", Printing::Text, &len);
        let factor = self.rng.range(1, 3);
        let add = self.rng.range(-4, 4);
        let mapped = format!("{array}.map(fn(x: i32) -> i32 {{ x * {factor} + {add} }})");
        self.add_typed("Array[i32]", Printing::Debug, &mapped);
        let divisor = self.rng.range(2, 4);
        let remainder = self.rng.range(0, divisor - 1);
        let filtered =
            format!("{array}.filter(fn(x: i32) -> Bool {{ x % {divisor} == {remainder} }})");
        self.add_typed("Array[i32]", Printing::Debug, &filtered);
    }

    /// A map that changes in place, and an older one that has to stay as it was.
    fn map_functions(&mut self, array: &str) {
        let divisor = self.rng.range(2, 4);
        let grouped = format!("{array}.group_by(fn(x: i32) -> i32 {{ x % {divisor} }})");
        self.add_typed("Map[i32, Array[i32]]", Printing::Debug, &grouped);
        let (key, value) = (self.rng.range(-3, 3), self.rng.range(-6, 6));
        let text = format!(
            "  let mut counts: Map[i32, i32] = Map.from_array([({key}, {value})])\n  \
             let before = counts\n  \
             for item in {array} {{\n    \
             counts = counts.insert_with(item % {divisor}, item, fn(old, new) old * 3 % 1009 + new)\n  \
             }}\n  \
             counts = counts.remove({key})\n  \
             Console.print_line(\"counts=${{before.debug()}} ${{counts.debug()}}\")"
        );
        writeln!(self.text, "{text}").ok();
    }

    fn for_loops(&mut self, array: &str, list: &str) {
        writeln!(
            self.text,
            "  for item in {array} {{ Console.print_line(\"item=${{item}}\") }}"
        )
        .ok();
        writeln!(
            self.text,
            "  for item in {list} {{ Console.print_line(\"list item=${{item}}\") }}"
        )
        .ok();
    }

    fn options_and_results(&mut self) {
        self.option_part();
        self.result_part();
        self.fail_part();
    }

    fn option_part(&mut self) {
        let cond = self.expr(Type::Bool, 1);
        let payload = self.expr(Type::I32, 1);
        let made = format!("if {cond} {{ Some({payload}) }} else {{ None }}");
        let var = self.add_typed("Option[i32]", Printing::Debug, &made);
        let matched = format!(
            "match ({var}) {{\n  Some(number) => \"some:${{number}}\"\n  None => \"none\"\n}}"
        );
        self.add_typed("String", Printing::Text, &matched);
    }

    fn result_part(&mut self) {
        let cond = self.expr(Type::Bool, 1);
        let payload = self.expr(Type::I32, 1);
        let word = numbers::text_word(self.rng);
        let made = format!("if {cond} {{ Ok({payload}) }} else {{ Err(\"{word}\") }}");
        let var = self.add_typed("Result[i32, String]", Printing::Debug, &made);
        let matched = Self::result_match(&var);
        self.add_typed("String", Printing::Text, &matched);
    }

    fn fail_part(&mut self) {
        let cond = self.expr(Type::Bool, 1);
        let payload = self.expr(Type::I32, 1);
        let word = numbers::text_word(self.rng);
        let tried =
            format!("attempt {{\n  if {cond} {{ Fail.raise(\"{word}\") }}\n  {payload}\n}}");
        let var = self.add_typed("Result[i32, String]", Printing::Debug, &tried);
        let matched = Self::result_match(&var);
        self.add_typed("String", Printing::Text, &matched);
    }

    fn result_match(var: &str) -> String {
        format!(
            "match ({var}) {{\n  Ok(number) => \"ok:${{number}}\"\n  Err(message) => \"err:${{message}}\"\n}}"
        )
    }
}
