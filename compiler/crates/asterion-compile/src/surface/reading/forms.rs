//! Types of an API after their aliases and with their type arguments put in.

use crate::surface::wire::{Api, Field, Payload, Record, Shape, Sum, Ty, Variant};

/// How deep types are followed, which ends a type that contains itself with new arguments.
pub(super) const DEPTH: usize = 64;

/// A type after its aliases, with its arguments put in.
pub(super) enum Form {
    /// A type of the standard library.
    Library {
        name: String,
        arguments: Vec<Ty>,
    },
    /// A type of the package or of another package.
    Own {
        name: String,
        shape: Shape,
    },
    Param(usize),
    Tuple(Vec<Ty>),
}

/// A type of `api` after its aliases, with its type arguments put in.
pub(super) fn resolve(api: &Api, ty: &Ty) -> Form {
    let mut ty = ty.clone();
    for _ in 0..DEPTH {
        let (name, arguments) = match ty {
            Ty::Param(position) => return Form::Param(position),
            Ty::Tuple(parts) => return Form::Tuple(parts),
            Ty::Named { name, arguments } => (name, arguments),
        };
        let Some(declared) = api.types.get(&name) else {
            return Form::Library { name, arguments };
        };
        match substitute_shape(&declared.shape, &arguments) {
            Shape::Alias(inner) => ty = inner,
            shape @ (Shape::Record(_) | Shape::Sum(_) | Shape::Checked(_) | Shape::ByHand(_)) => {
                return Form::Own { name, shape };
            }
        }
    }
    Form::Tuple(Vec::new())
}

/// What a checked type consists of, as a form.
pub(super) fn form_of(api: &Api, name: String, inner: Shape) -> Form {
    match inner {
        Shape::Alias(ty) => resolve(api, &ty),
        shape @ (Shape::Record(_) | Shape::Sum(_) | Shape::Checked(_) | Shape::ByHand(_)) => {
            Form::Own { name, shape }
        }
    }
}

/// `ty` with each type parameter replaced by its argument.
fn substitute(ty: &Ty, arguments: &[Ty]) -> Ty {
    match ty {
        Ty::Param(position) => arguments
            .get(*position)
            .cloned()
            .unwrap_or(Ty::Param(*position)),
        Ty::Tuple(parts) => Ty::Tuple(
            parts
                .iter()
                .map(|part| substitute(part, arguments))
                .collect(),
        ),
        Ty::Named {
            name,
            arguments: inner,
        } => {
            let inner = inner.iter().map(|ty| substitute(ty, arguments));
            Ty::named(name.clone(), inner.collect())
        }
    }
}

fn substitute_fields(fields: &[Field], arguments: &[Ty]) -> Vec<Field> {
    let fields = fields.iter().map(|field| Field {
        ty: substitute(&field.ty, arguments),
        ..field.clone()
    });
    fields.collect()
}

fn substitute_shape(shape: &Shape, arguments: &[Ty]) -> Shape {
    if arguments.is_empty() {
        return shape.clone();
    }
    match shape {
        Shape::Record(record) => Shape::Record(Record {
            ignores_unknown: record.ignores_unknown,
            fields: substitute_fields(&record.fields, arguments),
        }),
        Shape::Sum(sum) => {
            let variants = sum.variants.iter().map(|variant| Variant {
                name: variant.name.clone(),
                payload: match &variant.payload {
                    Payload::Nothing => Payload::Nothing,
                    Payload::OtherNames => Payload::OtherNames,
                    Payload::Labeled(fields) => {
                        Payload::Labeled(substitute_fields(fields, arguments))
                    }
                },
            });
            Shape::Sum(Sum {
                variants: variants.collect(),
                ..sum.clone()
            })
        }
        Shape::Alias(ty) => Shape::Alias(substitute(ty, arguments)),
        Shape::Checked(checked) => {
            let mut checked = checked.clone();
            checked.inner = substitute_shape(&checked.inner, arguments);
            Shape::Checked(checked)
        }
        Shape::ByHand(hash) => Shape::ByHand(hash.clone()),
    }
}
