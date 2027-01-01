//! Which type to write where the code does not say it (TYP-41).

use asterion_diag::{Edit, ErrorReported, Hint, Report};
use asterion_resolve::{
    Definition, Expr, ExprId, LocalId, Mutability, Pattern, PatternId, Rest, Statement,
    TypeDefinition,
};
use asterion_span::{NodeId, Symbol};
use asterion_spec::SpecRule;

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};
use crate::types::unify::{Origin, Unknown};

/// Whether the type in a message is the one to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Certainty {
    /// No other one fits.
    Only,
    /// There are others that fit as well.
    Example,
}

/// A `let` or `for` without a type, whose variable has an unknown type inside.
struct Unwritten {
    pattern: PatternId,
    ty: TyId,
    /// The pattern as it is written.
    name: String,
    /// What is around the pattern and its type.
    around: (&'static str, &'static str),
    /// A type for an example, if nothing is known about it.
    example: &'static str,
}

const LET: (&str, &str) = ("let ", " = ...");
const LET_MUT: (&str, &str) = ("let mut ", " = ...");
const FOR: (&str, &str) = ("for ", " in ...");

impl Checker<'_, '_> {
    /// Reports a type that could not be found out (TYP-41).
    pub(crate) fn unknown_type(&mut self, unknown: &Unknown) -> ErrorReported {
        let parameter = self.closure_parameter_at(unknown.node);
        let place = self.place(unknown.node);
        if let (Origin::Parameter, Some(name)) = (unknown.origin, parameter) {
            let name = self.text(name);
            let what = format!("the type of `{name}` is not known here");
            let hint = self.annotated_parameter(&name, unknown.node, unknown.node);
            return self.report(Report::new(SpecRule::TYP_41, place, what).hint(hint));
        }
        let ty = self.unifier.types.add(Ty::Variable(unknown.id));
        // One of several names after a `for` is no parameter.
        let is_parameter = unknown.origin == Origin::Parameter && self.unwritten_loop(ty).is_none();
        let what = match unknown.origin {
            Origin::Parameter if is_parameter => {
                "the type of this parameter is not known here".to_owned()
            }
            Origin::Generic { name, of } => format!(
                "the type `{}` of `{}` is not known here",
                self.text(name),
                self.text(of)
            ),
            Origin::Parameter
            | Origin::Literal
            | Origin::Result
            | Origin::Element
            | Origin::Effects
            | Origin::Endless
            | Origin::OfEffect { .. } => "the type of this is not known here".to_owned(),
        };
        let report = Report::new(SpecRule::TYP_41, place, what);
        if is_parameter {
            return self
                .report(report.note("write it after the parameter, as in `fn(x: i32) ...`"));
        }
        let report = self.with_annotation(report, unknown.node, ty);
        self.report(report)
    }

    /// Adds the type to write, and where, so that the unknown type `ty` of the code at `node` is
    /// known. If its fields are used and only one record of the module has them all, that is the
    /// type to write.
    pub(crate) fn with_annotation(&mut self, report: Report, node: NodeId, ty: TyId) -> Report {
        let items = self.items_of_loop(node);
        let found = self.unwritten_loop(ty);
        let found = found.or_else(|| self.unwritten(items.unwrap_or(ty)));
        let label = found.as_ref().map(|found| self.known_part(found));
        let whole = self.type_at(node, ty);
        let (meant, certainty) = self.record_with_fields(node);
        let before = self.unifier.changes();
        if let Some(items) = items {
            let array = self.unifier.types.add(Ty::Array(ty));
            let _is_possible = self.unifier.attempt(items, array);
        }
        if let Some(meant) = meant {
            let _is_possible = self.unifier.attempt(ty, meant);
        }
        let report = if let (Some(found), Some(label)) = (found, label) {
            let declared = self.body.patterns[found.pattern].node;
            let report = if declared == node {
                report
            } else {
                report.label(self.place(declared), label)
            };
            report.hint(self.annotated(&found, certainty))
        } else if let Some(whole) = whole {
            report.note(self.named_first(whole))
        } else {
            report.note("write its type where it is declared, as in `let items: Array[i32] = ...`")
        };
        self.unifier.undo(before);
        report
    }

    /// What the code says about the type of a variable.
    fn known_part(&self, found: &Unwritten) -> String {
        let name = &found.name;
        if let Ty::Variable(_) = self.unifier.get(found.ty) {
            return format!("the type of `{name}` is not written, and the code does not show it");
        }
        let known = self.writer().text(found.ty);
        format!("`{name}` has the type `{known}`, and the code does not show what `_` is")
    }

    /// The type of the items, if the code at `node` is the variable of a `for` that goes through
    /// something of an unknown type.
    fn items_of_loop(&self, node: NodeId) -> Option<TyId> {
        let expressions = || self.body.expressions.iter().map(|(_, expr)| &expr.content);
        let local = self.local_at(node)?;
        let items = expressions().find_map(|expr| {
            let Expr::For { pattern, items, .. } = expr else {
                return None;
            };
            let variable = &self.body.patterns[*pattern].content;
            (*variable == Pattern::Variable(local, None)).then_some(*items)
        })?;
        let ty = self.found.type_of(items)?;
        matches!(self.unifier.get(ty), Ty::Variable(_)).then_some(ty)
    }

    /// The first `let` without a type whose value has the unknown type `ty` inside.
    fn unwritten(&self, ty: TyId) -> Option<Unwritten> {
        let blocks = self.body.expressions.iter();
        let blocks = blocks.filter_map(|(_, expr)| {
            if let Expr::Block { statements, .. } = &expr.content {
                Some(statements)
            } else {
                None
            }
        });
        let lets = blocks.flatten().filter_map(|statement| match *statement {
            Statement::Let {
                pattern,
                annotation: None,
                value,
                ..
            } => self.unwritten_let(pattern, value, ty),
            Statement::Let { .. } | Statement::Defer(_) | Statement::Expression(_) => None,
        });
        lets.min_by_key(|found| self.body.patterns[found.pattern].node)
    }

    fn unwritten_let(&self, pattern: PatternId, value: ExprId, ty: TyId) -> Option<Unwritten> {
        let Pattern::Variable(local, None) = self.body.patterns[pattern].content else {
            return None;
        };
        self.written_name(local)?;
        let whole = self.found.type_of(value)?;
        let local = self.body.locals[local];
        self.contains(whole, ty).then(|| Unwritten {
            pattern,
            ty: whole,
            name: self.text(local.name),
            around: match local.mutability {
                Mutability::Mutable => LET_MUT,
                Mutability::Fixed => LET,
            },
            example: "Array[i32]",
        })
    }

    /// The first `for` without a type that goes through a stream whose values have the unknown type
    /// `ty` inside. The type of one value is shorter than that of the stream (EXP-19).
    fn unwritten_loop(&self, ty: TyId) -> Option<Unwritten> {
        let loops = self.body.expressions.iter().filter_map(|(_, expr)| {
            let Expr::For {
                pattern,
                annotation: None,
                items,
                ..
            } = expr.content
            else {
                return None;
            };
            let whole = self.found.type_of(items)?;
            self.source_of(whole)?;
            let Ty::Named(_, inside) = self.unifier.get(whole) else {
                return None;
            };
            let item = *inside.first()?;
            self.contains(item, ty).then_some(Unwritten {
                pattern,
                ty: item,
                name: self.names_in(pattern)?,
                around: FOR,
                example: "String",
            })
        });
        loops.min_by_key(|found| self.body.patterns[found.pattern].node)
    }

    /// A pattern of only names as it is written, such as `(name, count)` or `{ name, .. }`.
    fn names_in(&self, pattern: PatternId) -> Option<String> {
        match &self.body.patterns[pattern].content {
            Pattern::Variable(local, None) => Some(self.text(self.body.locals[*local].name)),
            Pattern::Wildcard => Some("_".to_owned()),
            Pattern::Tuple(parts) => {
                let parts = parts.iter().map(|part| self.names_in(*part));
                Some(format!(
                    "({})",
                    parts.collect::<Option<Vec<_>>>()?.join(", ")
                ))
            }
            Pattern::Record {
                constructor: None,
                fields,
                rest,
            } => {
                let names = fields.iter().map(|field| {
                    let name = self.text(field.name);
                    (self.names_in(field.pattern)? == name).then_some(name)
                });
                let mut names = names.collect::<Option<Vec<_>>>()?;
                names.extend((*rest == Rest::Ignored).then(|| "..".to_owned()));
                Some(format!("{{ {} }}", names.join(", ")))
            }
            Pattern::Error(_)
            | Pattern::Variable(_, Some(_))
            | Pattern::Literal(..)
            | Pattern::Constructor { .. }
            | Pattern::Record { .. }
            | Pattern::List { .. }
            | Pattern::Text(_)
            | Pattern::Or(_) => None,
        }
    }

    /// Whether a type at a `let` or a `for` would say what the unknown type `ty` is.
    pub(crate) fn has_unwritten(&self, ty: TyId) -> bool {
        self.unwritten_loop(ty).is_some() || self.unwritten(ty).is_some()
    }

    fn contains(&self, whole: TyId, ty: TyId) -> bool {
        let ty = self.unifier.resolve(ty);
        self.unifier.variables_in(whole).contains(&ty)
    }

    /// `let user: Result[User, DecodeError] = ...`, or `for user: User in ...`
    fn annotated(&self, found: &Unwritten, certainty: Certainty) -> Hint {
        let (name, written) = (&found.name, self.writer().text(found.ty));
        let (before, after) = found.around;
        let is_whole = self.unifier.variables_in(found.ty).is_empty();
        let line = |written: &str| format!("`{before}{name}: {written}{after}`");
        let message = if let Ty::Variable(_) = self.unifier.get(found.ty) {
            format!(
                "write its type after the name, as in {}",
                line(found.example)
            )
        } else if !is_whole {
            let line = line(&written);
            format!("write its type after the name, with the right one in place of `_`: {line}")
        } else if certainty == Certainty::Example {
            format!("write its type after the name, as in {}", line(&written))
        } else {
            format!("write its type after the name: {}", line(&written))
        };
        let edit = (is_whole && certainty == Certainty::Only).then(|| Edit::Replace {
            location: self.place(self.body.patterns[found.pattern].node),
            replacement: format!("{name}: {written}"),
        });
        Hint {
            message,
            edits: edit.into_iter().collect(),
        }
    }

    /// What to write if no `let` has the value.
    fn named_first(&self, whole: TyId) -> String {
        if let Ty::Variable(_) = self.unifier.get(whole) {
            let example = "`let value: Array[i32] = ...`";
            return format!("give it a name with its type first, as in {example}");
        }
        let written = self.writer().text(whole);
        let line = format!("`let value: {written} = ...`");
        if self.unifier.variables_in(whole).is_empty() {
            format!("give it a name with its type first, as in {line}")
        } else {
            format!(
                "give it a name with its type first, as in {line} with the right type in place \
                 of `_`"
            )
        }
    }

    /// The type of the value that has the unknown type `ty` inside: that of the `match` around the
    /// code at `node`, or of this code itself.
    fn type_at(&self, node: NodeId, ty: TyId) -> Option<TyId> {
        let expressions = || self.body.expressions.iter();
        let looked_at = expressions().filter_map(|(_, expr)| {
            let (Expr::Match { value, .. }
            | Expr::IfLet { value, .. }
            | Expr::WhileLet { value, .. }
            | Expr::For { items: value, .. }) = &expr.content
            else {
                return None;
            };
            Some(*value)
        });
        let own = expressions().filter_map(|(id, expr)| (expr.node == node).then_some(id));
        // The result of a call says more than the function.
        let calls = expressions().filter_map(|(id, expr)| {
            let Expr::Call { function, .. } = &expr.content else {
                return None;
            };
            (self.node(*function) == node).then_some(id)
        });
        looked_at.chain(calls).chain(own).find_map(|value| {
            let whole = self.found.type_of(value)?;
            self.contains(whole, ty).then_some(whole)
        })
    }

    /// The record of this module, own or imported, that has all fields which are used of the value
    /// at `node`, or at least one of them, and whether there are others.
    fn record_with_fields(&mut self, node: NodeId) -> (Option<TyId>, Certainty) {
        let fields = self.used_fields(node);
        let with_all = self.records_with(&fields);
        let first = with_all.first().copied();
        if first.is_some() {
            let certainty = if with_all.len() > 1 {
                Certainty::Example
            } else {
                Certainty::Only
            };
            return (first, certainty);
        }
        let mut each = fields.iter().map(|field| self.records_with(&[*field]));
        let first = each.find_map(|records| records.first().copied());
        let certainty = first.map_or(Certainty::Only, |_| Certainty::Example);
        (first, certainty)
    }

    pub(crate) fn records_with(&mut self, fields: &[Symbol]) -> Vec<TyId> {
        if fields.is_empty() {
            return Vec::new();
        }
        let own = self.context.names.own;
        let records = own.names().iter().filter_map(|name| {
            let Some(Definition::Type(item)) = own.find(*name) else {
                return None;
            };
            let declared = self.context.declared(item)?;
            let TypeDefinition::Record(own) = declared.definition else {
                return None;
            };
            let has = |field: &Symbol| own.iter().any(|own| own.name == *field);
            let fits = declared.generics.is_empty()
                && self.context.is_open(item, self.item)
                && fields.iter().all(has);
            fits.then_some(item)
        });
        let records: Vec<_> = records.collect();
        let types = &mut self.unifier.types;
        let records = records.into_iter();
        records
            .map(|item| types.add(Ty::Named(item, Box::default())))
            .collect()
    }

    /// Says what to write after the parameter `name` of a closure at `node`, whose fields are
    /// used at `used`.
    pub(crate) fn annotated_parameter(&mut self, name: &str, node: NodeId, used: NodeId) -> Hint {
        let (record, certainty) = self.record_with_fields(used);
        if name == "_" {
            let example = record.map(|record| self.writer().text(record));
            let example = example.unwrap_or_else(|| "i32".to_owned());
            return Hint {
                message: format!(
                    "write a closure with the type of its parameter, as in `fn(value: {example}) ...`"
                ),
                edits: Vec::new(),
            };
        }
        let (Some(record), Certainty::Only) = (record, certainty) else {
            let example = record.map(|record| self.writer().text(record));
            let example = example.unwrap_or_else(|| {
                let example = if self.has_position(used) {
                    "Array[i32]"
                } else {
                    "i32"
                };
                example.to_owned()
            });
            return Hint {
                message: format!("write it after the parameter, as in `fn({name}: {example})`"),
                edits: Vec::new(),
            };
        };
        let written = format!("{name}: {}", self.writer().text(record));
        Hint {
            message: format!("write it after the parameter: `fn({written})`"),
            edits: vec![Edit::Replace {
                location: self.place(node),
                replacement: written,
            }],
        }
    }

    /// Whether the code uses a position in the value at `node`, as in `items[0]`.
    fn has_position(&self, node: NodeId) -> bool {
        let mut expressions = self.body.expressions.iter();
        expressions.any(|(_, expr)| {
            matches!(expr.content, Expr::Index { value, .. } if self.node(value) == node)
        })
    }

    /// The variable that the code at `node` reads.
    fn local_at(&self, node: NodeId) -> Option<LocalId> {
        let mut expressions = self.body.expressions.iter();
        expressions.find_map(|(_, expr)| {
            let Expr::Local(local) = expr.content else {
                return None;
            };
            (expr.node == node).then_some(local)
        })
    }

    /// The fields that the code uses of the value at `node`, and of the same variable elsewhere, or
    /// those that the pattern at `node` names.
    fn used_fields(&self, node: NodeId) -> Vec<Symbol> {
        let mut patterns = self.body.patterns.iter();
        if let Some((_, pattern)) = patterns.find(|(_, pattern)| pattern.node == node)
            && let Pattern::Record { fields, .. } = &pattern.content
        {
            return fields.iter().map(|field| field.name).collect();
        }
        if let Some(name) = self.first_named_at(node) {
            return vec![name];
        }
        let expressions = || self.body.expressions.iter().map(|(_, expr)| expr);
        let local = self.local_at(node);
        let is_it = |value: ExprId| {
            let value = &self.body.expressions[value];
            let is_same = matches!(value.content, Expr::Local(other) if Some(other) == local);
            is_same || value.node == node
        };
        let fields = expressions().filter_map(|expr| {
            let Expr::Field { value, name } = expr.content else {
                return None;
            };
            is_it(value).then_some(name)
        });
        fields.collect()
    }
}
