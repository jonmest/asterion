//! `match`, and the variables of `let`.

use asterion_core::{Arm, Body, Expr, ExprId, Literal, Pattern, PatternId, Step, VariableId};
use asterion_span::UnorderedMap;

use crate::code::patterns::{Condition, Meaning, Variable};
use crate::code::statements;
use crate::code::statements::{Code, Target};
use crate::names::Names;
use crate::values;

/// Gives names to values that are looked at more than once.
pub(crate) fn name_values(body: &Body, names: &mut Names) -> UnorderedMap<ExprId, String> {
    let mut result = UnorderedMap::default();
    let mut name = |value: ExprId| {
        let is_fixed = |id: VariableId| !body.variables[id].is_mutable;
        if !matches!(body.expressions[value], Expr::Variable(id) if is_fixed(id)) {
            result.insert(value, names.unique("value"));
        }
    };
    for (_, expr) in body.expressions.iter() {
        if let Expr::Match { value, arms } = expr
            && !arms.is_empty()
            && !is_used_once(body, arms)
        {
            name(*value);
        }
        if let Expr::Block { steps, .. } = expr {
            let steps = steps.iter().filter(|step| !is_simple(body, step.pattern));
            for step in steps {
                name(step.value);
            }
        }
    }
    result
}

/// Whether the arms look at the value once, as those of `if` do.
fn is_used_once(body: &Body, arms: &[Arm]) -> bool {
    let [first, last] = arms else {
        return false;
    };
    let has_condition = first.condition.is_some() || last.condition.is_some();
    !has_condition && simple_uses(body, first.pattern) <= 1 && simple_uses(body, last.pattern) <= 1
}

/// How often the conditions and variables of a simple pattern read the value they look at. A
/// pattern with fields, parts, or alternatives is counted as more than once.
fn simple_uses(body: &Body, pattern: PatternId) -> usize {
    match &body.patterns[pattern] {
        Pattern::Any | Pattern::Literal(Literal::Unit) => 0,
        Pattern::Literal(_) => 1,
        Pattern::Fields { variant, fields } if fields.is_empty() => usize::from(variant.is_some()),
        Pattern::Wrapped(inner) => simple_uses(body, *inner),
        Pattern::Variable(..)
        | Pattern::Tuple(_)
        | Pattern::Array { .. }
        | Pattern::Fields { .. }
        | Pattern::Or(_) => 2,
    }
}

/// Whether a pattern is `_` or a single variable.
fn is_simple(body: &Body, pattern: PatternId) -> bool {
    let pattern = &body.patterns[pattern];
    matches!(pattern, Pattern::Any | Pattern::Variable(_, None))
}

/// A value that patterns are compared with.
struct Subject {
    /// The statement that gives it a name, if it needs one.
    declaration: String,
    /// The name, or the value itself if it is only used once.
    text: String,
    /// The same without parentheses around it.
    bare: String,
}

impl Subject {
    /// What has to hold for a pattern, as the condition of an `if`.
    fn condition(&self, meaning: &Meaning) -> String {
        match &meaning.conditions[..] {
            [Condition { text, .. }] if *text == self.text => self.bare.clone(),
            _ => meaning.condition(),
        }
    }
}

fn constant(name: &str, value: &str, depth: usize) -> String {
    format!("{}const {name} = {value};\n", statements::indent(depth))
}

fn constants(variables: &[Variable], depth: usize) -> String {
    let constants = variables.iter();
    let constants = constants.map(|Variable { name, value }| constant(name, value, depth));
    constants.collect()
}

/// Declares variables that get their values later.
fn declare(names: &[String], depth: usize) -> String {
    if names.is_empty() {
        return String::new();
    }
    format!("{}let {};\n", statements::indent(depth), names.join(", "))
}

/// An arm of a `match`, and whether it is the last one.
struct Case<'body> {
    arm: &'body Arm,
    meaning: Meaning,
    /// Whether it is certain that the pattern fits if none before it does.
    is_certain: bool,
}

impl Code<'_> {
    fn subject(&self, value: ExprId, depth: usize) -> Subject {
        let bare = self.expr(value, depth);
        if let Some(name) = self.named_values.get(&value) {
            let declaration = if self.jumping.contains(&value) {
                let names = [name.clone()];
                declare(&names, depth) + &self.statements(value, Target::Named(value), depth)
            } else {
                constant(name, &bare, depth)
            };
            return Subject {
                declaration,
                text: name.clone(),
                bare: name.clone(),
            };
        }
        Subject {
            declaration: String::new(),
            text: self.in_parentheses(value, &bare),
            bare,
        }
    }

    /// The arms that can be reached, with what their patterns mean.
    fn cases<'body>(&self, arms: &'body [Arm], subject: &str) -> Vec<Case<'body>> {
        let mut cases = Vec::new();
        for (position, arm) in arms.iter().enumerate() {
            let meaning = self.meaning(arm.pattern, subject);
            let is_last = position + 1 == arms.len();
            // The arms cover all values (EXP-15), so nothing has to be compared for the last one.
            let is_certain =
                meaning.conditions.is_empty() || (is_last && meaning.assigned.is_empty());
            let is_end = is_certain && arm.condition.is_none();
            cases.push(Case {
                arm,
                meaning,
                is_certain,
            });
            if is_end {
                break;
            }
        }
        cases
    }

    /// A step in a block.
    pub(crate) fn step(&self, step: Step, depth: usize) -> String {
        match self.body.patterns[step.pattern] {
            Pattern::Any => self.statements(step.value, Target::Ignored, depth),
            Pattern::Variable(variable, None) => {
                let name = self.variable(variable);
                if self.jumping.contains(&step.value) {
                    let target = Target::Variable(variable);
                    return declare(&[name.to_owned()], depth)
                        + &self.statements(step.value, target, depth);
                }
                let value = self.expr(step.value, depth);
                if self.body.variables[variable].is_mutable {
                    return format!("{}let {name} = {value};\n", statements::indent(depth));
                }
                constant(name, &value, depth)
            }
            Pattern::Variable(_, Some(_))
            | Pattern::Literal(_)
            | Pattern::Tuple(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_)
            | Pattern::Or(_) => {
                let subject = self.subject(step.value, depth);
                let meaning = self.meaning(step.pattern, &subject.text);
                let mut text = subject.declaration + &declare(&meaning.assigned, depth);
                if !meaning.assigned.is_empty() {
                    let condition = meaning.condition();
                    let statement = format!("{}{condition};\n", statements::indent(depth));
                    text.push_str(&statement);
                }
                text + &constants(&meaning.variables, depth)
            }
        }
    }

    /// The arms of a `match` as statements. If arms have conditions, the next arm follows if the
    /// condition does not hold. So an arm that is used leaves the function, or a block around all
    /// arms.
    pub(crate) fn branches(
        &self,
        value: ExprId,
        arms: &[Arm],
        target: Target,
        depth: usize,
    ) -> String {
        if arms.is_empty() {
            return self.statements(value, target, depth);
        }
        let subject = self.subject(value, depth);
        let cases = self.cases(arms, &subject.text);
        let mut code = subject.declaration.clone();
        for case in &cases {
            code.push_str(&declare(&case.meaning.assigned, depth));
        }
        let has_conditions = arms.iter().any(|arm| arm.condition.is_some());
        if has_conditions && target.leaves() {
            for case in &cases {
                code.push_str(&self.case_that_leaves(case, &subject, target, depth));
            }
        } else if has_conditions {
            let space = statements::indent(depth);
            let inside = cases.iter();
            let inside =
                inside.map(|case| self.case_that_leaves(case, &subject, target, depth + 1));
            let inside: String = inside.collect();
            let block = format!("{space}arms{}: {{\n{inside}{space}}}\n", depth + 1);
            code.push_str(&block);
        } else {
            code.push_str(&self.switch_or_chain(&cases, &subject, target, depth));
        }
        code
    }

    /// A JavaScript `switch` when the arms are literals without variable assignments, or the
    /// `if` chain otherwise.
    fn switch_or_chain(
        &self,
        cases: &[Case<'_>],
        subject: &Subject,
        target: Target,
        depth: usize,
    ) -> String {
        if target.leaves()
            && let Some(code) = self.try_switch(cases, subject, target, depth)
        {
            return code;
        }
        self.chain(cases, subject, target, depth)
    }

    /// The labels of a literal pattern or an `or` of literal patterns.
    fn switch_labels(&self, pattern: PatternId) -> Option<Vec<String>> {
        let body = self.body;
        match &body.patterns[pattern] {
            Pattern::Literal(Literal::Unit)
            | Pattern::Literal(Literal::Bool(_))
            | Pattern::Any
            | Pattern::Variable(..)
            | Pattern::Tuple(_)
            | Pattern::Array { .. }
            | Pattern::Fields { .. }
            | Pattern::Wrapped(_) => None,
            Pattern::Literal(literal) => Some(vec![values::literal(literal)]),
            Pattern::Or(parts) => {
                let mut labels = Vec::new();
                for part in parts {
                    labels.extend(self.switch_labels(*part)?);
                }
                Some(labels)
            }
        }
    }

    /// A `switch` over the subject for a match whose arms have no guards.
    fn try_switch(
        &self,
        cases: &[Case<'_>],
        subject: &Subject,
        target: Target,
        depth: usize,
    ) -> Option<String> {
        let space = statements::indent(depth);
        let label_indent = statements::indent(depth + 1);
        let close_indent = statements::indent(depth + 1);
        let mut text = format!("{space}switch ({}) {{\n", subject.text);
        for case in cases {
            if !case.meaning.assigned.is_empty() {
                return None;
            }
            let inside = depth + 2;
            let body = constants(&case.meaning.variables, inside)
                + &self.statements(case.arm.value, target, inside);
            if case.is_certain {
                let line = format!("{label_indent}default: {{\n{body}{close_indent}}}\n");
                text.push_str(&line);
                continue;
            }
            let labels = self.switch_labels(case.arm.pattern)?;
            for label in labels {
                let line = format!("{label_indent}case {label}:\n");
                text.push_str(&line);
            }
            let line = format!("{label_indent}{{\n{body}{close_indent}}}\n");
            text.push_str(&line);
        }
        let end = format!("{space}}}\n");
        text.push_str(&end);
        Some(text)
    }

    /// `if (...) { ... } else if (...) { ... } else { ... }`
    fn chain(&self, cases: &[Case<'_>], subject: &Subject, target: Target, depth: usize) -> String {
        let space = statements::indent(depth);
        let mut text = String::new();
        for (position, case) in cases.iter().enumerate() {
            let is_first = position == 0;
            let inside = if is_first && case.is_certain {
                depth
            } else {
                depth + 1
            };
            let code = constants(&case.meaning.variables, inside)
                + &self.statements(case.arm.value, target, inside);
            if is_first && case.is_certain {
                return code;
            }
            if !case.is_certain {
                let condition = subject.condition(&case.meaning);
                let start = if is_first { &space } else { " else " };
                let branch = format!("{start}if ({condition}) {{\n{code}{space}}}");
                text.push_str(&branch);
            } else if !code.is_empty() {
                let branch = format!(" else {{\n{code}{space}}}");
                text.push_str(&branch);
            }
        }
        text.push('\n');
        text
    }

    /// An arm that either leaves the function or lets the next arm follow.
    fn case_that_leaves(
        &self,
        case: &Case<'_>,
        subject: &Subject,
        target: Target,
        depth: usize,
    ) -> String {
        let around = depth;
        let pattern = (!case.is_certain).then(|| subject.condition(&case.meaning));
        when(pattern, depth, |depth| {
            let variables = constants(&case.meaning.variables, depth);
            let condition = case.arm.condition.map(|id| self.expr(id, depth));
            let value = when(condition, depth, |depth| {
                let code = self.statements(case.arm.value, target, depth);
                if target.leaves() {
                    return code;
                }
                code + &format!("{}break arms{around};\n", statements::indent(depth))
            });
            variables + &value
        })
    }

    /// A `match` in the middle of an expression, if no statements are needed for it.
    pub(crate) fn choice(&self, value: ExprId, arms: &[Arm], depth: usize) -> Option<String> {
        let has_condition = arms.iter().any(|arm| arm.condition.is_some());
        if has_condition || self.named_values.get(&value).is_some() {
            return None;
        }
        if arms.is_empty() {
            return Some(self.expr(value, depth));
        }
        let subject = self.operand(value, depth);
        let cases = self.cases(arms, &subject);
        if cases.iter().any(|case| case.meaning.has_variables()) {
            return None;
        }
        let mut text = String::new();
        for case in &cases {
            let value = self.expr(case.arm.value, depth);
            let part = if case.is_certain {
                value
            } else {
                format!("{} ? {value} : ", case.meaning.condition())
            };
            text.push_str(&part);
        }
        Some(text)
    }
}

/// Puts code into an `if`, if there is a condition.
fn when(condition: Option<String>, depth: usize, code: impl Fn(usize) -> String) -> String {
    match condition {
        None => code(depth),
        Some(condition) => {
            let space = statements::indent(depth);
            let code = code(depth + 1);
            format!("{space}if ({condition}) {{\n{code}{space}}}\n")
        }
    }
}
