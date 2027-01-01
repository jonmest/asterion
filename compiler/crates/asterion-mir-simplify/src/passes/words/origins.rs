//! What gives each node its value.

use std::collections::BTreeMap;

use asterion_mir::{Block, Function, LocalId, Statement, Static, StaticId, TypeBit, Value, blocks};

use super::needed::{Needed, Node};

#[derive(Debug, Clone)]
pub(super) enum Origin {
    Node(Node),
    Bits(Vec<TypeBit>),
    Unknown,
}

/// What gives each node its value.
pub(super) struct Origins<'statics> {
    pub(super) of: BTreeMap<Node, Vec<Origin>>,
    statics: &'statics [Static],
}

impl<'statics> Origins<'statics> {
    pub(super) fn of(function: &Function, needed: &Needed, statics: &'statics [Static]) -> Self {
        let mut origins = Self {
            of: BTreeMap::new(),
            statics,
        };
        for local in &function.parameters {
            origins.unknown_all(*local, needed);
        }
        origins.scan(&function.body, needed);
        origins
    }

    fn add(&mut self, node: Node, origin: Origin) {
        self.of.entry(node).or_default().push(origin);
    }

    fn unknown_all(&mut self, local: LocalId, needed: &Needed) {
        for path in needed.paths_of(local) {
            self.add(Node { local, path }, Origin::Unknown);
        }
    }

    fn scan(&mut self, Block(statements): &Block, needed: &Needed) {
        for statement in statements {
            match statement {
                Statement::Let(local, value) => self.define(*local, value, needed),
                Statement::Set(local, from) => self.copy(*local, *from, needed),
                Statement::SetField {
                    object,
                    field,
                    value,
                } => self.set_field(*object, *field, *value, needed),
                Statement::Stopped { value, signal, .. } => {
                    self.unknown_all(*value, needed);
                    self.unknown_all(*signal, needed);
                }
                Statement::TrySet {
                    changed, result, ..
                }
                | Statement::TryPush {
                    changed, result, ..
                } => {
                    self.unknown_all(*changed, needed);
                    self.unknown_all(*result, needed);
                }
                Statement::Declare(_)
                | Statement::SetGlobal(..)
                | Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Break(_)
                | Statement::Continue(_)
                | Statement::Return(_)
                | Statement::Further(_)
                | Statement::Unwind { .. }
                | Statement::Panic(..)
                | Statement::Dup(_)
                | Statement::Drop(_) => {}
            }
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner, needed);
            }
        }
    }

    fn define(&mut self, local: LocalId, value: &Value, needed: &Needed) {
        for path in needed.paths_of(local) {
            let node = Node {
                local,
                path: path.clone(),
            };
            self.one_origin(node, value, &path, needed);
        }
    }

    fn one_origin(&mut self, node: Node, value: &Value, path: &[u32], needed: &Needed) {
        match value {
            Value::Copy(from) => self.add(
                node,
                Origin::Node(Node {
                    local: *from,
                    path: path.to_vec(),
                }),
            ),
            Value::Field(object, field) => {
                let Some(target) = Node::inside(*object, *field, path) else {
                    self.add(node, Origin::Unknown);
                    return;
                };
                self.add(node, Origin::Node(target));
            }
            Value::Types(bits) if path.is_empty() => {
                self.add(node, Origin::Bits(bits.clone()));
            }
            Value::Closure(_, captures) => self.capture_origin(node, captures, path),
            Value::New { fields, .. } => self.field_origin(node, fields, path),
            Value::Static(id) => self.static_origin(node, *id, path),
            Value::Number(_)
            | Value::Absent
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::Count { .. }
            | Value::Call(..)
            | Value::Further(..)
            | Value::CallClosure(..)
            | Value::Runtime(..)
            | Value::Array(_)
            | Value::ArrayWide { .. }
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::ElementWide { .. }
            | Value::Types(_)
            | Value::Token(_) => {
                let _ = needed;
                self.add(node, Origin::Unknown);
            }
        }
    }

    fn static_origin(&mut self, node: Node, id: StaticId, path: &[u32]) {
        let Some((field, _)) = path.split_first() else {
            return;
        };
        let object = usize::try_from(id.0)
            .ok()
            .and_then(|id| self.statics.get(id));
        let Some(Static::Object { fields, .. }) = object else {
            return;
        };
        let field = usize::try_from(*field)
            .ok()
            .and_then(|field| fields.get(field));
        if field.is_some() {
            self.add(node, Origin::Unknown);
        }
    }

    fn capture_origin(&mut self, node: Node, captures: &[LocalId], path: &[u32]) {
        let Some((first, rest)) = path.split_first() else {
            return;
        };
        if *first == 0 {
            self.add(node, Origin::Unknown);
            return;
        }
        let position = usize::try_from(first.saturating_sub(1)).ok();
        match position.and_then(|position| captures.get(position).copied()) {
            Some(capture) => self.add(
                node,
                Origin::Node(Node {
                    local: capture,
                    path: rest.to_vec(),
                }),
            ),
            None => self.add(node, Origin::Unknown),
        }
    }

    fn field_origin(&mut self, node: Node, fields: &[LocalId], path: &[u32]) {
        let Some((first, rest)) = path.split_first() else {
            return;
        };
        let position = usize::try_from(*first).ok();
        if let Some(field) = position.and_then(|position| fields.get(position).copied()) {
            self.add(
                node,
                Origin::Node(Node {
                    local: field,
                    path: rest.to_vec(),
                }),
            );
        }
    }

    fn copy(&mut self, local: LocalId, from: LocalId, needed: &Needed) {
        for path in needed.paths_of(local) {
            let node = Node {
                local,
                path: path.clone(),
            };
            self.add(node, Origin::Node(Node { local: from, path }));
        }
    }

    fn set_field(&mut self, object: LocalId, field: u32, value: LocalId, needed: &Needed) {
        for path in needed.paths_of(object) {
            let Some((first, rest)) = path.split_first() else {
                continue;
            };
            if *first == field {
                let node = Node {
                    local: object,
                    path: path.clone(),
                };
                self.add(
                    node,
                    Origin::Node(Node {
                        local: value,
                        path: rest.to_vec(),
                    }),
                );
            }
        }
    }
}
