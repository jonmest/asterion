//! The code of derived functions. It is what a person would write, so all later steps treat it like
//! any other code.
//!
//! Every part of it has the place of the field that it is about, so that a message about a field
//! without `Eq` points there.

use asterion_span::{Arena, ItemId, NodeId, Symbol, SymbolTable};
use asterion_syntax::ast;

use crate::code::pattern_tree::{FieldPattern, Pattern, Rest};
use crate::code::tree::{
    Argument, Arm, Body, Expr, ExprId, FunctionOwner, Literal, Local, LocalId, Located, Mutability,
    PatternId,
};
use crate::derive::arbitrary::{self, Property};
use crate::derive::arguments::{Args, Comments};
use crate::derive::json::Json;
use crate::derive::rows;
use crate::derive::signature::{self, CSV, Derivable, DerivedFunction};
use crate::lowering::Lowering;
use crate::modules::names::{Constructor, Names};
use crate::signature::{Payload, SignatureKind, TypeDefinition, Variant};
use crate::source_map::{Declaration, Derivation};
use crate::types::TypeId;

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
    // The implementation reports it, and code for the wrong trait would only lead to more messages.
    lowering.derived_trait(declaration, derivation, node).ok()?;
    let check = lowering.checking_function(declaration, derivation, node);
    let check = check.ok()?;
    let SignatureKind::Type(definition, _) = lowering.type_declaration(item) else {
        return None;
    };
    let is_wrapper = matches!(definition, TypeDefinition::Wrapper(_));
    let symbols = lowering.names.program.symbols;
    let of = derivation.of?;
    let mut writer = Writer::new(&lowering.names, derivation, of, node)?;
    if derivation.function == DerivedFunction::Shape {
        let value = writer.shape(&definition, &lowering)?;
        return Some(writer.finish(lowering, Vec::new(), value));
    }
    if derivation.function == DerivedFunction::IsText {
        let value = writer.literal(Literal::Bool(true));
        return Some(writer.finish(lowering, Vec::new(), value));
    }
    let definition = Definition::new(&definition, derivation.ty, &lowering);
    let names = signature::parameters(of, symbols).into_iter();
    let parameters: Vec<_> = names.map(|name| writer.local(name)).collect();
    let value = match (of, &parameters[..]) {
        (Derivable::Eq | Derivable::Ord, [left, right]) => {
            writer.comparison(&definition, [*left, *right])
        }
        (Derivable::Debug | Derivable::Display, [value]) => {
            writer.text_or_parts(&definition, *value, &lowering.names)?
        }
        (Derivable::Encode | Derivable::ToAttribute, [value]) => {
            let json = Json::find(&lowering.names, of)?;
            writer.encoded(&definition, *value, &json.tree)
        }
        (Derivable::Decode | Derivable::FromAttribute, [value]) => {
            let json = Json::find(&lowering.names, of)?;
            let definition = (!is_wrapper).then_some(&definition);
            writer.checked(definition, *value, check, &json)
        }
        (Derivable::FromRow | Derivable::FromCsv, [row]) => {
            let column = rows::column(&lowering.names, of.module()?)?;
            writer.read_row(&definition, *row, column)
        }
        (Derivable::FromColumn, [cell]) => {
            let checks = rows::checks(&lowering.names)?;
            writer.read_column(&definition, *cell, check, checks)
        }
        (Derivable::ToPart, [value]) => {
            let name = writer.name_of_choice(definition.choices()?, *value);
            writer.call(&[name], node)
        }
        (Derivable::FromField, [text]) => {
            let unknown = signature::in_library(&lowering.names, CSV, "unknown_variant")?;
            let name = writer.read(*text);
            writer.choice_named(definition.choices()?, name, unknown, None)
        }
        (Derivable::Arguments, []) => {
            let comments = Comments::of(item, symbols);
            writer.reader(&definition, &comments, &Args::find(&lowering.names)?)
        }
        (Derivable::Arbitrary, []) => {
            writer.made_up(&definition, &Property::find(&lowering.names)?)
        }
        _ => return None,
    };
    Some(writer.finish(lowering, parameters, value))
}

/// What a type with `deriving` consists of.
pub(super) enum Definition {
    /// The fields of a record, each with its place.
    Record(Vec<(Symbol, NodeId)>),
    /// The variants of a sum type.
    Variants(Vec<Parts>),
}

impl Definition {
    fn new(definition: &TypeDefinition, ty: ItemId, lowering: &Lowering<'_>) -> Self {
        match definition {
            TypeDefinition::Record(fields) => {
                let fields = fields.iter().map(|field| (field.name, field.node));
                Self::Record(fields.collect())
            }
            TypeDefinition::Sum(variants) => {
                let parts = variants
                    .iter()
                    .map(|variant| Parts::new(variant, ty, lowering));
                let mut all: Vec<Parts> = Vec::new();
                for parts in parts {
                    // Two variants with the same name are a mistake, which is reported once.
                    if all.iter().all(|other| other.variant != parts.variant) {
                        all.push(parts);
                    }
                }
                Self::Variants(all)
            }
            // The implementation reports an alias. An `opaque` type around another has no function.
            TypeDefinition::Alias(_) | TypeDefinition::Wrapper(_) => Self::Record(Vec::new()),
        }
    }
}

/// What a variant contains.
pub(super) struct Parts {
    /// The name of the variant.
    pub(super) variant: Symbol,
    /// The names of the parts, if they have any.
    pub(super) labels: Option<Vec<Symbol>>,
    /// The place of each part.
    pub(super) nodes: Vec<NodeId>,
    /// Whether a part names the type itself, so that a value of it can be inside.
    pub(super) has_itself: bool,
}

impl Parts {
    fn new(variant: &Variant, ty: ItemId, lowering: &Lowering<'_>) -> Self {
        let inside: Vec<TypeId> = match &variant.payload {
            Payload::Nothing => Vec::new(),
            Payload::Positional(types) => types.clone(),
            Payload::Labeled(fields) => fields.iter().map(|field| field.ty).collect(),
        };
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
            variant: variant.name,
            labels,
            nodes,
            has_itself: inside
                .iter()
                .any(|part| arbitrary::names(lowering, *part, ty)),
        }
    }
}

pub(super) struct Writer<'symbols> {
    pub(super) symbols: &'symbols SymbolTable,
    /// The type with `deriving`.
    pub(super) ty: ItemId,
    pub(super) of: Derivable,
    /// The function that is written, which calls the same one for each part.
    pub(super) function: DerivedFunction,
    /// The trait.
    pub(super) item: ItemId,
    pub(super) ordering: ItemId,
    /// The place of the trait after `deriving`.
    pub(super) node: NodeId,
    expressions: Arena<Located<Expr>>,
    patterns: Arena<Located<Pattern>>,
    locals: Arena<Local>,
}

impl<'symbols> Writer<'symbols> {
    /// A writer that has written nothing yet, or `None` if the library lacks what it needs.
    fn new(
        names: &Names<'symbols>,
        derivation: &Derivation,
        of: Derivable,
        node: NodeId,
    ) -> Option<Self> {
        Some(Self {
            symbols: names.program.symbols,
            ty: derivation.ty,
            of,
            function: derivation.function,
            item: signature::home(names, of)?,
            ordering: signature::in_prelude(names, "Ordering")?,
            node,
            expressions: Arena::default(),
            patterns: Arena::default(),
            locals: Arena::default(),
        })
    }
}

impl Writer<'_> {
    /// The code of the function, whose parts are written.
    fn finish(self, lowering: Lowering<'_>, parameters: Vec<LocalId>, value: ExprId) -> Body {
        Body {
            expressions: self.expressions,
            patterns: self.patterns,
            types: lowering.types,
            locals: self.locals,
            parameters,
            value,
        }
    }

    pub(super) fn local(&mut self, name: Symbol) -> LocalId {
        self.locals.alloc(Local {
            name,
            mutability: Mutability::Fixed,
            node: self.node,
        })
    }

    pub(super) fn add(&mut self, content: Expr, node: NodeId) -> ExprId {
        self.expressions.alloc(Located { content, node })
    }

    pub(super) fn pattern(&mut self, content: Pattern) -> PatternId {
        let node = self.node;
        self.patterns.alloc(Located { content, node })
    }

    pub(super) fn read(&mut self, local: LocalId) -> ExprId {
        self.add(Expr::Local(local), self.node)
    }

    pub(super) fn field(&mut self, of: LocalId, name: Symbol, node: NodeId) -> ExprId {
        let value = self.add(Expr::Local(of), node);
        self.add(Expr::Field { value, name }, node)
    }

    pub(super) fn choose(&mut self, value: ExprId, arms: Vec<(PatternId, ExprId)>) -> ExprId {
        let arms = arms.into_iter().map(|(pattern, value)| Arm {
            pattern,
            guard: None,
            value,
        });
        let arms = arms.collect();
        self.add(Expr::Match { value, arms }, self.node)
    }

    pub(super) fn literal(&mut self, literal: Literal) -> ExprId {
        self.add(Expr::Literal(literal), self.node)
    }

    /// Calls the function of the trait, as in `Ord.compare(left, right)`.
    pub(super) fn call(&mut self, values: &[ExprId], node: NodeId) -> ExprId {
        let function = Expr::FunctionOf {
            of: FunctionOwner::Trait(self.item),
            name: self.symbols.intern(self.function.name(self.of)),
        };
        let function = self.add(function, node);
        let arguments = values.iter().map(|value| Argument {
            label: None,
            value: *value,
            node,
        });
        let arguments = arguments.collect();
        self.add(
            Expr::Call {
                function,
                arguments,
            },
            node,
        )
    }

    /// A pattern that gives each part a name, and the values of these names.
    pub(super) fn open(&mut self, parts: &Parts, side: &str) -> (PatternId, Vec<ExprId>) {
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
    pub(super) fn fitting(&mut self, parts: &Parts, inside: Vec<PatternId>) -> PatternId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: parts.variant,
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
