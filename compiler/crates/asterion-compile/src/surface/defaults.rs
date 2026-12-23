//! Default values of parameters, as the public declarations of a package show them (EXP-65, PKG-14).

use asterion_resolve::{DefaultValue, Literal};

use crate::project::Project;

/// A default value as it is written, without what is before its name or its tag. One with an error
/// is empty.
pub(crate) fn text(project: &Project<'_>, value: DefaultValue) -> String {
    let name = |name| project.text(name);
    match value {
        DefaultValue::Literal(value) => literal(project, value),
        DefaultValue::Negative(value) => format!("-{}", literal(project, value)),
        DefaultValue::Variant(variant) => name(variant),
        DefaultValue::Empty => "[]".to_owned(),
        DefaultValue::Constant(item) => name(item.name),
        DefaultValue::Tagged { tag, text } => format!("{}{:?}", name(tag.name), name(text)),
        DefaultValue::Caller => "caller".to_owned(),
        DefaultValue::Error(_) => String::new(),
    }
}

fn literal(project: &Project<'_>, literal: Literal) -> String {
    match literal {
        Literal::Integer { value, .. } => value.to_string(),
        Literal::Float { digits, .. } => project.text(digits),
        Literal::Char(value) => format!("{value:?}"),
        Literal::String(text) => format!("{:?}", project.text(text)),
        Literal::Bool(value) => value.to_string(),
    }
}
