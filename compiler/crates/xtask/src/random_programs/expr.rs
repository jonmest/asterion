//! Expressions built from the language constructs of a random program.

use super::features::Features;
use super::numbers::{self, Random};
use super::types::{Decls, Field, Type, VariantShape};
use super::values;

/// A function that generated expressions may call.
#[derive(Clone)]
pub(crate) struct Sig {
    pub(crate) name: String,
    pub(crate) params: Vec<Type>,
    pub(crate) return_ty: Type,
}

/// State shared while one expression or main body is generated.
pub(crate) struct Ctx<'program> {
    pub(crate) rng: &'program mut Random,
    pub(crate) features: Features,
    pub(crate) decls: &'program Decls,
    pub(crate) callables: &'program [Sig],
    locals: usize,
}

impl<'program> Ctx<'program> {
    /// Makes a context with a fresh local counter.
    pub(crate) fn new(
        rng: &'program mut Random,
        features: Features,
        decls: &'program Decls,
        callables: &'program [Sig],
    ) -> Self {
        Self {
            rng,
            features,
            decls,
            callables,
            locals: 0,
        }
    }

    /// A local name that is new in this expression.
    pub(crate) fn fresh(&mut self) -> String {
        let name = format!("x{}", self.locals);
        self.locals += 1;
        name
    }
}

/// Variables in scope, grouped by their type.
#[derive(Clone, Default)]
pub(crate) struct Env {
    entries: Vec<(Type, Vec<String>)>,
}

impl Env {
    /// An environment with no variables.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Adds a variable of type `ty`.
    pub(crate) fn add(&mut self, ty: Type, name: &str) {
        for (known, names) in &mut self.entries {
            if *known == ty {
                names.push(name.to_owned());
                return;
            }
        }
        self.entries.push((ty, vec![name.to_owned()]));
    }

    /// A random variable of type `ty`, if there is one.
    pub(crate) fn pick(&self, rng: &mut Random, ty: &Type) -> Option<String> {
        for (known, names) in &self.entries {
            if known == ty && !names.is_empty() {
                let at = usize::try_from(rng.below(u64::try_from(names.len()).unwrap_or(1)))
                    .unwrap_or(0);
                return names.get(at).cloned();
            }
        }
        None
    }

    /// A variable of type `ty` with some probability, or `None`.
    pub(crate) fn maybe_pick(&self, rng: &mut Random, ty: &Type) -> Option<String> {
        if rng.below(10) < 5 {
            self.pick(rng, ty)
        } else {
            None
        }
    }
}

/// An expression of type `ty` at nesting depth `depth`.
pub(crate) fn value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    if depth == 0 {
        return base(ctx, env, ty, 0);
    }
    match ctx.rng.below(14) {
        0 => if_value(ctx, env, ty, depth),
        1 => let_value(ctx, env, ty, depth),
        2 => match_value(ctx, env, ty, depth).unwrap_or_else(|| base(ctx, env, ty, depth)),
        3 => call_value(ctx, env, ty, depth).unwrap_or_else(|| base(ctx, env, ty, depth)),
        4 if ctx.features.closures_and_loops() && ty.is_integer() => while_value(ctx, ty),
        5 if ctx.features.closures_and_loops() && ty.is_scalar() => {
            closure_value(ctx, env, ty, depth)
        }
        6 => field_read_value(ctx, env, ty, depth).unwrap_or_else(|| base(ctx, env, ty, depth)),
        7 if ty == Type::String => values::string_expr(ctx.rng, env),
        8 if ctx.features.records_and_sums() && matches!(ty, Type::Record(_) | Type::Sum(_)) => {
            base(ctx, env, ty, depth)
        }
        _ => base(ctx, env, ty, depth),
    }
}

fn base(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    match ty {
        Type::Record(index) => record_value(ctx, env, index, depth),
        Type::Sum(index) => sum_value(ctx, env, index, depth),
        Type::I32 | Type::I64 | Type::F64 | Type::Bool | Type::String => {
            values::scalar_expr(ctx.rng, ty, depth, env)
        }
    }
}

fn if_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let cond = values::bool_expr(ctx.rng, 1, env);
    let yes = value(ctx, env, ty, depth - 1);
    let no = value(ctx, env, ty, depth - 1);
    format!("if {cond} {{ {yes} }} else {{ {no} }}")
}

fn let_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let name = ctx.fresh();
    let type_text = ctx.decls.type_text(ty);
    let init = value(ctx, env, ty, depth - 1);
    let mut inner = env.clone();
    inner.add(ty, &name);
    let body = value(ctx, &inner, ty, depth - 1);
    format!("{{ let {name}: {type_text} = {init}; let _ = {name}; {body} }}")
}

fn match_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> Option<String> {
    let use_options = ctx.features.options_and_fail() && ctx.rng.below(2) == 0;
    if use_options {
        return Some(option_or_result_match(ctx, env, ty, depth));
    }
    if ctx.features.records_and_sums() && !ctx.decls.sums.is_empty() {
        return Some(sum_match_value(ctx, env, ty, depth));
    }
    if ctx.features.options_and_fail() {
        return Some(option_or_result_match(ctx, env, ty, depth));
    }
    None
}

fn option_or_result_match(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    if ctx.rng.below(2) == 0 {
        option_match(ctx, env, ty, depth)
    } else {
        result_match(ctx, env, ty, depth)
    }
}

fn option_match(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let cond = values::bool_expr(ctx.rng, 1, env);
    let payload = values::i32_expr(ctx.rng, 1, env);
    let scrutinee = format!("if {cond} {{ Some({payload}) }} else {{ None }}");
    let name = ctx.fresh();
    let mut inner = env.clone();
    inner.add(Type::I32, &name);
    let some_body = value(ctx, &inner, ty, depth - 1);
    let none_body = value(ctx, env, ty, depth - 1);
    format!(
        "match ({scrutinee}) {{\n  Some({name}) => {{ let _ = {name}; {some_body} }}\n  None => {none_body}\n}}"
    )
}

fn result_match(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let cond = values::bool_expr(ctx.rng, 1, env);
    let payload = values::i32_expr(ctx.rng, 1, env);
    let word = numbers::text_word(ctx.rng);
    let scrutinee = format!("if {cond} {{ Ok({payload}) }} else {{ Err(\"{word}\") }}");
    let ok_name = ctx.fresh();
    let err_name = ctx.fresh();
    let mut ok_env = env.clone();
    ok_env.add(Type::I32, &ok_name);
    let ok_body = value(ctx, &ok_env, ty, depth - 1);
    let mut err_env = env.clone();
    err_env.add(Type::String, &err_name);
    let err_body = value(ctx, &err_env, ty, depth - 1);
    format!(
        "match ({scrutinee}) {{\n  Ok({ok_name}) => {{ let _ = {ok_name}; {ok_body} }}\n  Err({err_name}) => {{ let _ = {err_name}; {err_body} }}\n}}"
    )
}

fn sum_match_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let count = ctx.decls.sums.len();
    let index = usize::try_from(ctx.rng.below(u64::try_from(count).unwrap_or(1))).unwrap_or(0);
    let scrutinee = sum_value(ctx, env, index, depth - 1);
    let arms = sum_match_arms(ctx, env, index, ty, depth - 1);
    format!("match ({scrutinee}) {{\n{arms}\n}}")
}

fn sum_match_arms(ctx: &mut Ctx<'_>, env: &Env, index: usize, ty: Type, depth: u32) -> String {
    let Some(sum) = ctx.decls.sums.get(index) else {
        return String::new();
    };
    let mut variants = Vec::new();
    for variant in &sum.variants {
        variants.push(variant.name.clone());
    }
    let shapes: Vec<VariantShape> = sum.variants.iter().map(|v| v.shape.clone()).collect();
    let mut arms = Vec::new();
    for (name, shape) in variants.into_iter().zip(shapes) {
        let (pattern, bindings) = bind_variant(ctx, &name, &shape);
        let body = value(ctx, env, ty, depth);
        let arm = if bindings.is_empty() {
            format!("  {pattern} => {body}")
        } else {
            let uses: Vec<String> = bindings
                .iter()
                .map(|name| format!("let _ = {name};"))
                .collect();
            format!("  {pattern} => {{ {} {body} }}", uses.join(" "))
        };
        arms.push(arm);
    }
    arms.join("\n")
}

fn bind_variant(ctx: &mut Ctx<'_>, name: &str, shape: &VariantShape) -> (String, Vec<String>) {
    match shape {
        VariantShape::Empty => (name.to_owned(), Vec::new()),
        VariantShape::Unnamed(types) => {
            let names: Vec<String> = types.iter().map(|_| ctx.fresh()).collect();
            let pattern = format!("{name}({})", names.join(", "));
            (pattern, names)
        }
        VariantShape::Named(fields) => {
            let mut parts = Vec::new();
            let mut names = Vec::new();
            for field in fields {
                let local = ctx.fresh();
                parts.push(format!("{}: {local}", field.name));
                names.push(local);
            }
            (format!("{name} {{ {} }}", parts.join(", ")), names)
        }
    }
}

fn call_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> Option<String> {
    let mut matches = Vec::new();
    for (position, sig) in ctx.callables.iter().enumerate() {
        if sig.return_ty == ty {
            matches.push(position);
        }
    }
    let at = usize::try_from(ctx.rng.below(u64::try_from(matches.len()).unwrap_or(1))).unwrap_or(0);
    let position = *matches.get(at)?;
    let sig: Sig = ctx.callables.get(position)?.clone();
    let mut args = Vec::new();
    for param in &sig.params {
        args.push(value(ctx, env, *param, depth - 1));
    }
    Some(format!("{}({})", sig.name, args.join(", ")))
}

fn while_value(ctx: &mut Ctx<'_>, ty: Type) -> String {
    let start = ctx.rng.range(-2, 2);
    let limit = ctx.rng.range(2, 6);
    let factor = ctx.rng.range(1, 3);
    let add = ctx.rng.range(-2, 2);
    let total = ctx.fresh();
    let step = ctx.fresh();
    let text = ctx.decls.type_text(ty);
    format!(
        "{{ let mut {total}: {text} = {start}; let mut {step}: {text} = 0; while {step} < {limit} {{ {total} = {total} + {step} * {factor} + {add}; {step} = {step} + 1 }}; {total} }}"
    )
}

/// A closure literal of type `fn(T) -> T`.
pub(crate) fn closure_literal(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let param = ctx.fresh();
    let mut inner = env.clone();
    inner.add(ty, &param);
    let body = value(ctx, &inner, ty, depth.saturating_sub(1));
    let text = ctx.decls.type_text(ty);
    format!("fn({param}: {text}) -> {text} {{ let _ = {param}; {body} }}")
}

/// A closure of type `fn(T) -> T`, applied to an argument of `T`.
pub(crate) fn closure_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> String {
    let arg = value(ctx, env, ty, depth.saturating_sub(1));
    let literal = closure_literal(ctx, env, ty, depth);
    format!("({literal})({arg})")
}

fn field_read_value(ctx: &mut Ctx<'_>, env: &Env, ty: Type, depth: u32) -> Option<String> {
    let mut fields = Vec::new();
    for (record_index, record) in ctx.decls.records.iter().enumerate() {
        for (field_index, field) in record.fields.iter().enumerate() {
            if field.ty == ty {
                fields.push((record_index, field_index));
            }
        }
    }
    let at = usize::try_from(ctx.rng.below(u64::try_from(fields.len()).unwrap_or(1))).unwrap_or(0);
    let (record_index, field_index) = *fields.get(at)?;
    let record = ctx.decls.records.get(record_index)?;
    let record_name = record.name.clone();
    let field = record.fields.get(field_index)?.clone();
    let base = record_value(ctx, env, record_index, depth - 1);
    let local = ctx.fresh();
    if ctx.rng.below(2) == 0 {
        let new_value = value(ctx, env, ty, depth - 1);
        let updated = ctx.fresh();
        let updated_expr = format!(
            "{{ let {updated}: {record_name} = {{ {local} with {}: {new_value} }}; {updated}.{} }}",
            field.name, field.name
        );
        return Some(format!(
            "{{ let {local}: {record_name} = {base}; {updated_expr} }}"
        ));
    }
    Some(format!(
        "{{ let {local}: {record_name} = {base}; {local}.{} }}",
        field.name
    ))
}

fn record_value(ctx: &mut Ctx<'_>, env: &Env, index: usize, depth: u32) -> String {
    if depth > 0 && ctx.rng.below(3) == 0 {
        return record_update_value(ctx, env, index, depth);
    }
    record_construct(ctx, env, index, depth)
}

fn record_update_value(ctx: &mut Ctx<'_>, env: &Env, index: usize, depth: u32) -> String {
    let Some(record) = ctx.decls.records.get(index) else {
        return "0".to_owned();
    };
    let name = record.name.clone();
    let fields = record.fields.clone();
    if fields.is_empty() {
        return record_construct(ctx, env, index, depth);
    }
    let at = usize::try_from(ctx.rng.below(u64::try_from(fields.len()).unwrap_or(1))).unwrap_or(0);
    let Some(field) = fields.get(at) else {
        return record_construct(ctx, env, index, depth);
    };
    let base = record_construct(ctx, env, index, depth - 1);
    let new_value = value(ctx, env, field.ty, depth - 1);
    let local = ctx.fresh();
    format!(
        "{{ let {local}: {name} = {base}; {{ {local} with {}: {new_value} }} }}",
        field.name
    )
}

fn record_construct(ctx: &mut Ctx<'_>, env: &Env, index: usize, depth: u32) -> String {
    let Some(record) = ctx.decls.records.get(index) else {
        return "0".to_owned();
    };
    let name = record.name.clone();
    let fields = record.fields.clone();
    let mut parts = Vec::new();
    for field in &fields {
        let field_value = value(ctx, env, field.ty, depth.saturating_sub(1));
        parts.push(format!("{}: {field_value}", field.name));
    }
    format!("{name} {{ {} }}", parts.join(", "))
}

/// Constructs a random variant of the sum type at `index`.
pub(crate) fn sum_value(ctx: &mut Ctx<'_>, env: &Env, index: usize, depth: u32) -> String {
    let Some(sum) = ctx.decls.sums.get(index) else {
        return "0".to_owned();
    };
    let variants_len = sum.variants.len();
    let at = usize::try_from(ctx.rng.below(u64::try_from(variants_len).unwrap_or(1))).unwrap_or(0);
    let Some(variant) = sum.variants.get(at) else {
        return "0".to_owned();
    };
    let name = variant.name.clone();
    let shape = variant.shape.clone();
    match shape {
        VariantShape::Empty => name,
        VariantShape::Unnamed(types) => {
            let mut values = Vec::new();
            for ty in types {
                values.push(value(ctx, env, ty, depth.saturating_sub(1)));
            }
            format!("{name}({})", values.join(", "))
        }
        VariantShape::Named(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|field: &Field| {
                    let field_value = value(ctx, env, field.ty, depth.saturating_sub(1));
                    format!("{}: {field_value}", field.name)
                })
                .collect();
            format!("{name} {{ {} }}", parts.join(", "))
        }
    }
}

fn field_var_use(bindings: &[String]) -> String {
    let pieces: Vec<String> = bindings
        .iter()
        .map(|name| format!(":${{{name}.debug()}}"))
        .collect();
    pieces.join("")
}

/// A complete match on a sum-valued variable, producing a `String`.
pub(crate) fn match_sum_text(ctx: &mut Ctx<'_>, variable: &str, index: usize) -> String {
    let Some(sum) = ctx.decls.sums.get(index) else {
        return "match 0 { _ => \"\" }".to_owned();
    };
    let variants: Vec<(String, VariantShape)> = sum
        .variants
        .iter()
        .map(|variant| (variant.name.clone(), variant.shape.clone()))
        .collect();
    let mut arms = Vec::new();
    for (name, shape) in variants {
        let (pattern, bindings) = bind_variant(ctx, &name, &shape);
        let described = format!("\"{}{}\"", name, field_var_use(&bindings));
        arms.push(format!("  {pattern} => {described}"));
    }
    format!("match ({variable}) {{\n{}\n}}", arms.join("\n"))
}
