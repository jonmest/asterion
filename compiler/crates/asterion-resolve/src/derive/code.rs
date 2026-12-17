//! The code of derived functions. It is what a person would write, so all later steps treat it like
//! any other code.
//!
//! Every part of it has the place of the field that it is about, so that a message about a field
//! without `Eq` points there.

use asterion_span::{Arena, ItemId, NodeId, Symbol, SymbolTable};
use asterion_syntax::ast;

use crate::code::pattern_tree::{FieldPattern, Pattern, Rest};
use crate::code::tree::{
    Argument, Arm, BinaryOperator, Body, Expr, ExprId, FunctionOwner, Literal, Local, LocalId,
    Located, Mutability, PatternId,
};
use crate::derive::signature;
use crate::derive::signature::Derivable;
use crate::lowering::Lowering;
use crate::modules::names::{Constructor, Primitive};
use crate::signature::{Payload, SignatureKind, TypeDefinition, Variant};
use crate::source_map::{Declaration, Derivation};

/// The code of a derived function. Returns `None` for the implementation around it.
pub(crate) fn body(
    declaration: &Declaration,
    derivation: &Derivation,
    mut lowering: Lowering<'_>,
) -> Option<Body> {
    derivation.implementation?;
    let ast::Item::TypeDecl(item) = &declaration.syntax else {
        return None;
    };
    let node = lowering.node(ast::AstNode::syntax(&derivation.syntax).clone());
    let SignatureKind::Type(definition, _) = lowering.type_declaration(item) else {
        return None;
    };
    let symbols = lowering.names.program.symbols;
    let mut writer = Writer {
        symbols,
        ty: derivation.ty,
        of: derivation.of,
        ord: signature::in_prelude(&lowering.names, "Ord")?,
        ordering: signature::in_prelude(&lowering.names, "Ordering")?,
        node,
        expressions: Arena::default(),
        patterns: Arena::default(),
        locals: Arena::default(),
    };
    let sides = signature::parameters(symbols).map(|name| writer.local(name));
    let value = writer.value(&definition, sides, &lowering);
    Some(Body {
        expressions: writer.expressions,
        patterns: writer.patterns,
        types: lowering.types,
        locals: writer.locals,
        parameters: sides.into(),
        value,
    })
}

/// What a variant contains, or a type that wraps another.
struct Parts {
    /// The name of the variant.
    variant: Option<Symbol>,
    /// The names of the parts, if they have any.
    labels: Option<Vec<Symbol>>,
    /// The place of each part.
    nodes: Vec<NodeId>,
}

impl Parts {
    fn new(variant: &Variant, lowering: &Lowering<'_>) -> Self {
        let (labels, nodes) = match &variant.payload {
            Payload::Nothing => (None, Vec::new()),
            Payload::Positional(types) => {
                let nodes = types.iter().map(|ty| lowering.types[*ty].node);
                (None, nodes.collect())
            }
            Payload::Labeled(fields) => (
                Some(fields.iter().map(|field| field.name).collect()),
                fields.iter().map(|field| field.node).collect(),
            ),
        };
        Self {
            variant: Some(variant.name),
            labels,
            nodes,
        }
    }
}

/// Two values that are compared.
#[derive(Clone, Copy)]
struct Pair {
    left: ExprId,
    right: ExprId,
    /// The place of the field.
    node: NodeId,
}

struct Writer<'symbols> {
    symbols: &'symbols SymbolTable,
    /// The type with `deriving`.
    ty: ItemId,
    of: Derivable,
    ord: ItemId,
    ordering: ItemId,
    /// The place of the trait after `deriving`.
    node: NodeId,
    expressions: Arena<Located<Expr>>,
    patterns: Arena<Located<Pattern>>,
    locals: Arena<Local>,
}

impl Writer<'_> {
    /// Compares two values of the type.
    fn value(
        &mut self,
        definition: &TypeDefinition,
        sides: [LocalId; 2],
        lowering: &Lowering<'_>,
    ) -> ExprId {
        match definition {
            TypeDefinition::Record(fields) => {
                let mut pairs = Vec::new();
                for field in fields {
                    let [left, right] = sides.map(|side| self.field(side, field.name, field.node));
                    pairs.push(Pair {
                        left,
                        right,
                        node: field.node,
                    });
                }
                self.all(&pairs)
            }
            TypeDefinition::Sum(variants) => {
                let parts = variants.iter().map(|variant| Parts::new(variant, lowering));
                let mut all: Vec<Parts> = Vec::new();
                for parts in parts {
                    // Two variants with the same name are a mistake, which is reported once.
                    if all.iter().all(|other| other.variant != parts.variant) {
                        all.push(parts);
                    }
                }
                self.variants(&all, sides)
            }
            TypeDefinition::Wrapper(ty) => {
                let parts = Parts {
                    variant: None,
                    labels: None,
                    nodes: vec![lowering.types[*ty].node],
                };
                self.variants(&[parts], sides)
            }
            TypeDefinition::Alias(_) => self.all(&[]),
        }
    }

    fn local(&mut self, name: Symbol) -> LocalId {
        self.locals.alloc(Local {
            name,
            mutability: Mutability::Fixed,
            node: self.node,
        })
    }

    fn add(&mut self, content: Expr, node: NodeId) -> ExprId {
        self.expressions.alloc(Located { content, node })
    }

    fn pattern(&mut self, content: Pattern) -> PatternId {
        let node = self.node;
        self.patterns.alloc(Located { content, node })
    }

    fn read(&mut self, local: LocalId) -> ExprId {
        self.add(Expr::Local(local), self.node)
    }

    fn field(&mut self, of: LocalId, name: Symbol, node: NodeId) -> ExprId {
        let value = self.add(Expr::Local(of), node);
        self.add(Expr::Field { value, name }, node)
    }

    fn choose(&mut self, value: ExprId, arms: Vec<(PatternId, ExprId)>) -> ExprId {
        let arms = arms.into_iter().map(|(pattern, value)| Arm {
            pattern,
            guard: None,
            value,
        });
        let arms = arms.collect();
        self.add(Expr::Match { value, arms }, self.node)
    }

    fn literal(&mut self, literal: Literal) -> ExprId {
        self.add(Expr::Literal(literal), self.node)
    }

    /// `Ordering.Equal`
    fn equal(&self) -> Constructor {
        Constructor::Variant {
            of: self.ordering,
            name: self.symbols.intern("Equal"),
        }
    }

    /// Compares all pairs, the first one first. Both halves are written in the same way, so that
    /// the code is not nested deeply even if there are very many.
    fn all(&mut self, pairs: &[Pair]) -> ExprId {
        match (pairs, self.of) {
            ([], Derivable::Eq) => self.literal(Literal::Bool(true)),
            ([], Derivable::Ord) => {
                let equal = self.equal();
                self.add(Expr::Constructor(equal), self.node)
            }
            ([pair], Derivable::Eq) => {
                let (left, right) = (pair.left, pair.right);
                let operator = BinaryOperator::Equal;
                let content = Expr::Binary {
                    operator,
                    left,
                    right,
                };
                self.add(content, pair.node)
            }
            ([pair], Derivable::Ord) => self.compare(*pair),
            (_, of) => {
                let (first, second) = pairs.split_at(pairs.len() / 2);
                let (first, second) = (self.all(first), self.all(second));
                match of {
                    Derivable::Eq => {
                        let content = Expr::Binary {
                            operator: BinaryOperator::And,
                            left: first,
                            right: second,
                        };
                        self.add(content, self.node)
                    }
                    Derivable::Ord => self.unless_equal(first, second),
                }
            }
        }
    }

    /// `Ord.compare(left, right)`
    fn compare(&mut self, Pair { left, right, node }: Pair) -> ExprId {
        let function = Expr::FunctionOf {
            of: FunctionOwner::Trait(self.ord),
            name: self.symbols.intern(Derivable::Ord.function()),
        };
        let function = self.add(function, node);
        let arguments = [left, right].map(|value| Argument {
            label: None,
            value,
            node,
        });
        let content = Expr::Call {
            function,
            arguments: arguments.into(),
        };
        self.add(content, node)
    }

    /// `match first { Equal => second, result => result }`
    fn unless_equal(&mut self, first: ExprId, second: ExprId) -> ExprId {
        let constructor = self.equal();
        let equal = self.pattern(Pattern::Constructor {
            constructor,
            payload: None,
        });
        let result = self.local(self.symbols.intern("result"));
        let other = self.pattern(Pattern::Variable(result, None));
        let result = self.read(result);
        self.choose(first, vec![(equal, second), (other, result)])
    }

    /// Compares two values of a sum type: first which variant they are, then what is in them.
    fn variants(&mut self, all: &[Parts], sides: [LocalId; 2]) -> ExprId {
        let same = self.same_variant(all, sides);
        if self.of == Derivable::Eq || all.len() < 2 {
            return same;
        }
        let [left, right] = sides.map(|side| self.position(all, side));
        let node = self.node;
        let positions = self.compare(Pair { left, right, node });
        self.unless_equal(positions, same)
    }

    /// Compares what is inside if both values are the same variant. If they are not, this says
    /// `false` or, because their order was found out before, `Equal`.
    fn same_variant(&mut self, all: &[Parts], [left, right]: [LocalId; 2]) -> ExprId {
        let mut arms = Vec::new();
        for parts in all {
            // Nothing is left to compare, and the arm for all others does the same.
            if self.of == Derivable::Ord && parts.nodes.is_empty() && all.len() > 1 {
                continue;
            }
            let (left_pattern, left) = self.open(parts, "left");
            let (right_pattern, right_values) = self.open(parts, "right");
            let pairs = left.into_iter().zip(right_values).zip(&parts.nodes);
            let pairs = pairs.map(|((left, right), node)| Pair {
                left,
                right,
                node: *node,
            });
            let inside = self.all(&pairs.collect::<Vec<_>>());
            let mut inner = vec![(right_pattern, inside)];
            if all.len() > 1 {
                inner.push(self.otherwise());
            }
            let right = self.read(right);
            arms.push((left_pattern, self.choose(right, inner)));
        }
        if arms.len() < all.len() {
            arms.push(self.otherwise());
        }
        let left = self.read(left);
        self.choose(left, arms)
    }

    /// `_ => false` or `_ => Equal`
    fn otherwise(&mut self) -> (PatternId, ExprId) {
        let any = self.pattern(Pattern::Wildcard);
        let value = match self.of {
            Derivable::Eq => self.literal(Literal::Bool(false)),
            Derivable::Ord => self.all(&[]),
        };
        (any, value)
    }

    /// The position of the variant of a value (TYP-25).
    fn position(&mut self, all: &[Parts], of: LocalId) -> ExprId {
        let mut arms = Vec::new();
        for (parts, position) in all.iter().zip(0..) {
            let ignored = parts.nodes.iter().map(|_| Pattern::Wildcard);
            let ignored: Vec<_> = ignored.collect();
            let ignored = ignored.into_iter().map(|any| self.pattern(any)).collect();
            let pattern = self.fitting(parts, ignored);
            let value = Expr::Literal(Literal::Integer {
                value: position,
                suffix: Some(Primitive::I32),
            });
            arms.push((pattern, self.add(value, self.node)));
        }
        let value = self.read(of);
        self.choose(value, arms)
    }

    /// A pattern that gives each part a name, and the values of these names.
    fn open(&mut self, parts: &Parts, side: &str) -> (PatternId, Vec<ExprId>) {
        let mut patterns = Vec::new();
        let mut values = Vec::new();
        for (position, node) in parts.nodes.iter().enumerate() {
            let label = parts
                .labels
                .as_ref()
                .and_then(|labels| labels.get(position));
            let label =
                label.map_or_else(|| position.to_string(), |label| self.symbols.text(*label));
            let local = self.local(self.symbols.intern(&format!("{side}_{label}")));
            patterns.push(self.pattern(Pattern::Variable(local, None)));
            values.push(self.add(Expr::Local(local), *node));
        }
        (self.fitting(parts, patterns), values)
    }

    /// The pattern for a variant with these patterns inside.
    fn fitting(&mut self, parts: &Parts, inside: Vec<PatternId>) -> PatternId {
        let constructor = match parts.variant {
            Some(name) => Constructor::Variant { of: self.ty, name },
            None => Constructor::Type(self.ty),
        };
        let Some(labels) = &parts.labels else {
            let payload = (!inside.is_empty()).then(|| inside.into());
            return self.pattern(Pattern::Constructor {
                constructor,
                payload,
            });
        };
        let node = self.node;
        let fields = labels
            .iter()
            .zip(inside)
            .map(|(name, pattern)| FieldPattern {
                name: *name,
                pattern,
                node,
            });
        let fields = fields.collect();
        self.pattern(Pattern::Record {
            constructor: Some(constructor),
            fields,
            rest: Rest::Nothing,
        })
    }
}
