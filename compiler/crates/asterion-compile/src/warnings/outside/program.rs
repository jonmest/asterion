//! Follows the values from outside through the functions of the program, each after the
//! functions that it calls, and warns where one reaches an operation that can panic (TYP-65).

use std::mem;

use asterion_check::Checked;
use asterion_diag::Diagnostics;
use asterion_resolve::{Author, Expr, Literal, PackageId, Program, SignatureKind, UnaryOperator};
use asterion_span::{ItemId, NodeId, UnorderedMap, UnorderedSet};
use asterion_spec::library::paths;

use crate::project::{Project, Resolved};
use crate::warnings::outside::found::{Known, Met, Operations, Warning};
use crate::warnings::outside::order::{self, Circle};
use crate::warnings::outside::report;
use crate::warnings::outside::table::{Does, Key, Table};
use crate::warnings::outside::walk::{self, Code, Walk};

/// The warnings for the functions of the program itself. Tests, test files, and other packages
/// get none, and are not followed.
pub(crate) fn warnings<'code>(
    project: &Project<'_>,
    program: Program<'_>,
    own: &[Resolved<'code>],
    checked: &FindChecked<'code>,
) -> Diagnostics {
    let codes = codes(project, program, own, checked);
    let mut known = Known {
        program,
        table: Table::new(program),
        summaries: UnorderedMap::default(),
        requests: UnorderedMap::default(),
        operations: Operations::default(),
        constants: constants(own),
        wrappers: wrappers(program),
    };
    for code in &codes {
        entries(*code, &mut known);
    }
    let mut found = walk_all(&codes, &mut known);
    // A value goes from the code that performs an operation to the clause of its handler, wherever both are. So
    // whoever gets one is walked once more.
    let mut is_new = true;
    while is_new {
        is_new = false;
        for met in mem::take(&mut found.met) {
            is_new |= known.operations.add(met);
        }
        if is_new {
            known.summaries = UnorderedMap::default();
            found = walk_all(&codes, &mut known);
        }
    }
    let mut diagnostics = Diagnostics::default();
    let mut reported: UnorderedSet<(ItemId, NodeId)> = UnorderedSet::default();
    for warning in found.warnings {
        if reported.insert((warning.sink.item, warning.sink.node)) {
            diagnostics.warning(report::report(&warning, program));
        }
    }
    diagnostics
}

/// The values outside of functions whose code is a whole number, such as `let most: i32 = 10`.
fn constants(own: &[Resolved<'_>]) -> UnorderedMap<ItemId, i128> {
    let mut constants = UnorderedMap::default();
    for declaration in own {
        let is_const = matches!(declaration.signature.kind, SignatureKind::Const(_));
        let Some(body) = declaration.body.filter(|_| is_const) else {
            continue;
        };
        let mut value = &body.expressions[body.value].content;
        let mut is_negative = false;
        if let Expr::Unary {
            operator: UnaryOperator::Negate,
            operand,
        } = value
        {
            value = &body.expressions[*operand].content;
            is_negative = true;
        }
        if let Expr::Literal(Literal::Integer { value, .. }) = value {
            let value = i128::from(*value);
            let negated = 0_i128.saturating_sub(value);
            constants.insert(declaration.item, if is_negative { negated } else { value });
        }
    }
    constants
}

/// The types `Result` and `Option`.
fn wrappers(program: Program<'_>) -> Vec<ItemId> {
    let named = [(paths::RESULT, "Result"), (paths::OPTION, "Option")];
    let found = named.into_iter().filter_map(|(module, name)| {
        let file = program.modules.find(module)?;
        let given = program.given(file, program.symbols.find(name)?)?;
        Some(given.item.id)
    });
    found.collect()
}

/// Finds what the checker found out about a declaration.
type FindChecked<'code> = dyn Fn(ItemId) -> Option<&'code Checked> + 'code;

/// The functions that are followed: those of the program, and what they use of other packages, because a value
/// can come through an operation there.
fn codes<'code>(
    project: &Project<'_>,
    program: Program<'_>,
    own: &[Resolved<'code>],
    checked: &FindChecked<'code>,
) -> Vec<Code<'code>> {
    let mut codes = Vec::new();
    for declaration in own {
        let item = declaration.item;
        let file = project.file(item.file);
        let is_test = program.modules.is_test_file(item.file)
            || matches!(declaration.signature.kind, SignatureKind::Test);
        if is_test || file.syntax_error.is_some() {
            continue;
        }
        let (Some(body), Some(checked)) = (declaration.body, checked(item)) else {
            continue;
        };
        // Nothing in what `deriving` writes divides or takes a position, and it can be long.
        if body.author == Author::Deriving {
            continue;
        }
        let mut expressions = body.expressions.iter();
        if expressions.any(|(_, expr)| matches!(expr.content, Expr::Error(_))) {
            continue;
        }
        codes.push(Code {
            item,
            body,
            checked,
            is_own: file.package == PackageId::PROGRAM,
        });
    }
    used(codes)
}

/// Those of `codes` that the program has or uses.
fn used(codes: Vec<Code<'_>>) -> Vec<Code<'_>> {
    let mut others = UnorderedMap::default();
    let foreign = codes.iter().filter(|code| !code.is_own);
    for code in foreign {
        others.insert(code.item, *code);
    }
    let mut left: Vec<Code<'_>> = codes.iter().copied().filter(|code| code.is_own).collect();
    let mut needed: UnorderedSet<ItemId> = UnorderedSet::default();
    while let Some(code) = left.pop() {
        for used in &code.checked.uses {
            if let Some(other) = others.get(&used.item)
                && needed.insert(used.item)
            {
                left.push(*other);
            }
        }
    }
    let mut codes = codes;
    codes.retain(|code| code.is_own || needed.contains(&code.item));
    codes
}

/// Notes the functions that `code` gives to a function of the standard library that calls them
/// with a value from outside, as `Route.get("/", answer)`.
fn entries(code: Code<'_>, known: &mut Known<'_>) {
    for (id, expr) in code.body.expressions.iter() {
        let Expr::Call {
            function,
            arguments,
        } = &expr.content
        else {
            continue;
        };
        let Some(callee) = code.checked.functions.get(function).map(|used| used.item) else {
            continue;
        };
        let passed = walk::passed(code, id, None, arguments);
        let given = |parameter: usize| {
            let found = passed.iter().find(|passed| passed.parameter == parameter)?;
            let value = &code.body.expressions[found.value].content;
            let is_function = matches!(value, Expr::Function(_) | Expr::FunctionOf { .. });
            let used = code.checked.functions.get(&found.value);
            used.filter(|_| is_function).map(|used| used.item)
        };
        for does in known.table.find(Key::Function(callee.file, callee.name)) {
            if let Does::Calls(parameter, source) = *does
                && let Some(handler) = given(parameter)
            {
                known.requests.insert(handler, source);
            }
        }
    }
}

/// What the walk over all functions found.
#[derive(Default)]
struct All {
    warnings: Vec<Warning>,
    met: Vec<Met>,
}

/// Walks the functions, each after those that it calls, and returns the warnings in that order.
fn walk_all(codes: &[Code<'_>], known: &mut Known<'_>) -> All {
    let mut positions = UnorderedMap::default();
    for (position, code) in codes.iter().enumerate() {
        positions.insert(code.item, position);
    }
    let calls: Vec<Vec<usize>> = codes
        .iter()
        .map(|code| {
            let used = code.checked.uses.iter();
            used.filter_map(|used| positions.get(&used.item).copied())
                .collect()
        })
        .collect();
    let mut all = All::default();
    for group in order::groups(&calls) {
        for member in &group.members {
            let Some(code) = codes.get(*member) else {
                continue;
            };
            let found = Walk::new(*code, known).function();
            all.met.extend(found.met);
            // Another package gets no warnings, and what its functions do with their parameters is not said.
            if !code.is_own {
                continue;
            }
            all.warnings.extend(found.warnings);
            // A function that calls itself gets no summary, so its calls are not followed.
            if group.circle == Circle::No {
                known.summaries.insert(code.item, found.summary);
            }
        }
    }
    all
}
