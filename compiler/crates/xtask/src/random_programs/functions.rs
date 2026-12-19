//! The user-defined functions of a random program.

use std::fmt::Write as _;

use super::env::{Ctx, Env, Sig};
use super::expr;
use super::features::Features;
use super::numbers::{self, Random};
use super::types::{Decls, Type};

/// One parameter of an ordinary function.
#[derive(Clone)]
pub(crate) struct Param {
    pub(crate) name: String,
    pub(crate) ty: Type,
}

/// What kind of body a function has.
#[derive(Clone, Copy)]
pub(crate) enum FunctionKind {
    Plain,
    HigherOrder(Type),
    GenericDisplay,
    GenericEq,
}

/// A function declaration of a random program.
#[derive(Clone)]
pub(crate) struct FunctionDecl {
    pub(crate) name: String,
    pub(crate) kind: FunctionKind,
    pub(crate) params: Vec<Param>,
    pub(crate) return_ty: Type,
}

impl FunctionDecl {
    /// A signature for calling this function as a plain earlier function.
    pub(crate) fn plain_sig(&self) -> Option<Sig> {
        if !matches!(self.kind, FunctionKind::Plain) {
            return None;
        }
        let params = self.params.iter().map(|param| param.ty).collect();
        Some(Sig {
            name: self.name.clone(),
            params,
            return_ty: self.return_ty,
        })
    }
}

/// Plans the function declarations of a program.
pub(crate) fn plan(rng: &mut Random, features: Features, decls: &Decls) -> Vec<FunctionDecl> {
    let mut count = usize::try_from(rng.below(5)).unwrap_or(0);
    if features.generic_bound() && count == 0 {
        count = 1;
    }
    if features.generic_bound() && features.closures_and_loops() && count == 1 {
        count = 2;
    }
    let mut kinds: Vec<Option<FunctionKind>> = vec![None; count];
    if features.generic_bound() && count > 0 {
        let at = usize::try_from(rng.below(u64::try_from(count).unwrap_or(1))).unwrap_or(0);
        let kind = if rng.below(2) == 0 {
            FunctionKind::GenericDisplay
        } else {
            FunctionKind::GenericEq
        };
        if let Some(slot) = kinds.get_mut(at) {
            *slot = Some(kind);
        }
    }
    if features.closures_and_loops() {
        let free: Vec<usize> = kinds
            .iter()
            .enumerate()
            .filter_map(|(position, kind)| kind.is_none().then_some(position))
            .collect();
        if !free.is_empty() {
            let at =
                usize::try_from(rng.below(u64::try_from(free.len()).unwrap_or(1))).unwrap_or(0);
            let value_ty = random_scalar(rng);
            if let Some(position) = free.get(at)
                && let Some(slot) = kinds.get_mut(*position)
            {
                *slot = Some(FunctionKind::HigherOrder(value_ty));
            }
        }
    }
    let mut functions = Vec::new();
    for (position, kind) in kinds.into_iter().enumerate() {
        let name = numbers::function_name(rng, position);
        functions.push(make_function(rng, decls, name, kind));
    }
    functions
}

fn random_scalar(rng: &mut Random) -> Type {
    let at = usize::try_from(rng.below(5)).unwrap_or(0);
    Type::SCALARS.get(at).copied().unwrap_or(Type::I32)
}

fn make_function(
    rng: &mut Random,
    decls: &Decls,
    name: String,
    kind: Option<FunctionKind>,
) -> FunctionDecl {
    match kind {
        None | Some(FunctionKind::Plain) => make_plain_function(rng, decls, name),
        Some(FunctionKind::HigherOrder(ty)) => FunctionDecl {
            name,
            kind: FunctionKind::HigherOrder(ty),
            params: Vec::new(),
            return_ty: ty,
        },
        Some(FunctionKind::GenericDisplay) => FunctionDecl {
            name,
            kind: FunctionKind::GenericDisplay,
            params: Vec::new(),
            return_ty: Type::String,
        },
        Some(FunctionKind::GenericEq) => FunctionDecl {
            name,
            kind: FunctionKind::GenericEq,
            params: Vec::new(),
            return_ty: Type::Bool,
        },
    }
}

fn make_plain_function(rng: &mut Random, decls: &Decls, name: String) -> FunctionDecl {
    let param_count = usize::try_from(rng.below(4)).unwrap_or(0);
    let params = (0..param_count)
        .map(|position| Param {
            name: format!("p{position}"),
            ty: decls.random_type(rng),
        })
        .collect();
    let return_ty = decls.random_type(rng);
    FunctionDecl {
        name,
        kind: FunctionKind::Plain,
        params,
        return_ty,
    }
}

/// Renders every function in order, so each body sees only earlier functions.
pub(crate) fn render_all(
    functions: &[FunctionDecl],
    rng: &mut Random,
    features: Features,
    decls: &Decls,
) -> String {
    let mut source = String::new();
    let mut earlier: Vec<Sig> = Vec::new();
    for function in functions {
        let rendered = render_one(function, rng, features, decls, &earlier);
        source.push_str(&rendered);
        if let Some(sig) = function.plain_sig() {
            earlier.push(sig);
        }
    }
    source
}

fn render_one(
    function: &FunctionDecl,
    rng: &mut Random,
    features: Features,
    decls: &Decls,
    earlier: &[Sig],
) -> String {
    match &function.kind {
        FunctionKind::Plain => render_plain(function, rng, features, decls, earlier),
        FunctionKind::HigherOrder(ty) => render_higher_order(function, *ty, decls),
        FunctionKind::GenericDisplay => {
            let word = numbers::text_word(rng);
            format!(
                "fn {}[T: Display](value: T) -> String {{ \"{word}: ${{value}}\" }}\n\n",
                function.name
            )
        }
        FunctionKind::GenericEq => format!(
            "fn {}[T: Eq](left: T, right: T) -> Bool {{ left == right }}\n\n",
            function.name
        ),
    }
}

fn render_plain(
    function: &FunctionDecl,
    rng: &mut Random,
    features: Features,
    decls: &Decls,
    earlier: &[Sig],
) -> String {
    let mut ctx = Ctx::new(rng, features, decls, earlier);
    let mut env = Env::new();
    let mut params = Vec::new();
    for param in &function.params {
        env.add(param.ty, &param.name);
        params.push(format!("{}: {}", param.name, decls.type_text(param.ty)));
    }
    let body = expr::value(&mut ctx, &env, function.return_ty, 2);
    let mut text = format!(
        "fn {}({}) -> {} {{\n",
        function.name,
        params.join(", "),
        decls.type_text(function.return_ty)
    );
    for param in &function.params {
        writeln!(text, "  let _ = {}", param.name).ok();
    }
    write!(text, "  {body}\n}}\n\n").ok();
    text
}

fn render_higher_order(function: &FunctionDecl, ty: Type, decls: &Decls) -> String {
    let text = decls.type_text(ty);
    format!(
        "fn {}(x: {text}, f: fn({text}) -> {text}) -> {text} {{ f(x) }}\n\n",
        function.name
    )
}
