//! The code of derived functions. It is what a person would write, so all later steps treat it like
//! any other code.
//!
//! Every part of it has the place of the field that it is about, so that a message about a field
//! without `Eq` points there.

use asterion_diag::ErrorReported;
use asterion_span::{Arena, ItemId, NodeId, Symbol, SymbolTable};
use asterion_syntax::ast;

use crate::code::pattern_tree::{FieldPattern, Pattern, Rest};
use crate::code::tree::{
    Argument, Arm, Body, Expr, ExprId, FunctionOwner, Literal, Local, LocalId, Located, Mutability,
    PatternId,
};
use crate::derive::arbitrary::{self, Property};
use crate::derive::arguments::Args;
use crate::derive::json::Json;
use crate::derive::signature::{self, Derivable, DerivedFunction};
use crate::lowering::Lowering;
use crate::modules::names::{Constructor, Names};
use crate::signature::{Field, Payload, Takes, TypeDefinition, Variant};
use crate::source_map::{Author, Declaration, Derivation};
use crate::types::{NameStyle, Outside, TypeId, variants};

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
    let of = derivation.of?;
    let mut outside = Outside::of(&derivation.syntax, lowering.names.program.symbols);
    if of == Derivable::Shaped {
        // It is written with the first of the two traits that need it, and `Decode` can be the second.
        let mut all = item.deriving().into_iter().flat_map(|list| list.traits());
        outside.ignores_unknown = all.any(|one| one.setting("unknown").is_some());
    }
    let definition = lowering.type_definition(item, &[outside.style]);
    let is_wrapper = matches!(definition, TypeDefinition::Wrapper(_));
    let mut writer = Writer::new(&lowering.names, derivation, outside, node)?;
    if let Some(error) = variants::mistake(&definition) {
        return Some(writer.wrong(lowering, error));
    }
    if of == Derivable::Shaped {
        let shape = writer.shape(&definition, &lowering)?;
        return Some(writer.finish(lowering, Vec::new(), shape));
    }
    let mut definition = Definition::new(&definition, derivation.ty, outside.style, &lowering);
    if !of.is_for_the_outside() {
        definition.keep_names_of_the_code();
    }
    let parameters = writer.parameters();
    let plan = Written {
        definition: &definition,
        item,
        of,
        ty: derivation.ty,
        check,
        is_wrapper,
    };
    let value = written(&mut writer, &lowering, &plan, &parameters)?;
    Some(writer.finish(lowering, parameters, value))
}

/// What a derived function is about.
struct Written<'declared> {
    definition: &'declared Definition,
    item: &'declared ast::TypeDecl,
    of: Derivable,
    ty: ItemId,
    check: Option<ItemId>,
    is_wrapper: bool,
}

/// The value that the derived function gives, before it is finished.
fn written(
    writer: &mut Writer<'_>,
    lowering: &Lowering<'_>,
    plan: &Written<'_>,
    parameters: &[LocalId],
) -> Option<ExprId> {
    let Written {
        definition,
        item,
        of,
        ty,
        check,
        is_wrapper,
    } = *plan;
    if of == Derivable::Decode && writer.function == DerivedFunction::Read {
        let json = Json::find(&lowering.names)?;
        let reader = *parameters.first()?;
        return Some(if is_wrapper || check.is_some() {
            writer.no_read(&json)
        } else {
            writer.read_direct(definition, reader, &json)
        });
    }
    if of == Derivable::Encode && writer.function == DerivedFunction::Write {
        let self_local = *parameters.first()?;
        let writer_local = *parameters.get(1)?;
        return Some(writer.write_direct(definition, self_local, writer_local));
    }
    let value = match (of, parameters) {
        (Derivable::Eq | Derivable::Ord, &[one, two]) => writer.comparison(definition, [one, two]),
        (Derivable::Ord, [value]) => writer.hash(definition, *value, &lowering.names)?,
        (Derivable::Debug | Derivable::Display, [value]) => {
            writer.text_or_parts(definition, *value, &lowering.names)?
        }
        (Derivable::Encode, [value]) => {
            let json = Json::find(&lowering.names)?;
            writer.encoded(definition, *value, &json.tree)
        }
        (Derivable::Decode, [value]) => {
            let json = Json::find(&lowering.names)?;
            let definition = (!is_wrapper).then_some(definition);
            writer.checked(definition, *value, check, &json)
        }
        (of, [value]) if of.is_in_a_table() => {
            let definition = (!is_wrapper).then_some(definition);
            writer.of_rows(definition, *value, check, &lowering.names)?
        }
        (Derivable::Arguments, []) => {
            writer.reader(definition, item, &Args::find(&lowering.names, ty)?)
        }
        (Derivable::Arbitrary, []) => writer.made_up(definition, &Property::find(&lowering.names)?),
        _ => return None,
    };
    Some(value)
}

/// What a type with `deriving` consists of.
pub(super) enum Definition {
    /// The fields of a record.
    Record(Vec<RecordField>),
    /// The variants of a sum type.
    Variants(Vec<Parts>),
}

impl Definition {
    /// The parts of the type, with their names for the outside as `style` says (TYP-67).
    fn new(
        definition: &TypeDefinition,
        ty: ItemId,
        style: Option<NameStyle>,
        lowering: &Lowering<'_>,
    ) -> Self {
        let symbols = lowering.names.program.symbols;
        match definition {
            TypeDefinition::Record(fields) => {
                let fields = fields.iter().map(|field| RecordField {
                    name: field.name,
                    outside: field.outside(style, symbols),
                    node: field.node,
                });
                Self::Record(fields.collect())
            }
            TypeDefinition::Sum(variants) => {
                let parts = variants
                    .iter()
                    .map(|variant| Parts::new(variant, ty, style, lowering));
                let mut all: Vec<Parts> = Vec::new();
                for mut parts in parts {
                    // So are two with the same name for the outside (TYP-67).
                    if all.iter().any(|other| other.outside == parts.outside) {
                        parts.outside = parts.variant;
                    }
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

impl Definition {
    /// Takes the names in the code for the outside too, as for `Debug`, which is for developers.
    fn keep_names_of_the_code(&mut self) {
        match self {
            Self::Record(fields) => {
                for field in fields {
                    field.outside = field.name;
                }
            }
            Self::Variants(all) => {
                for parts in all {
                    parts.outside = parts.variant;
                    for label in parts.labels.iter_mut().flatten() {
                        label.outside = label.name;
                    }
                }
            }
        }
    }
}

/// A field of a record or of a variant.
#[derive(Clone, Copy)]
pub(super) struct RecordField {
    pub(super) name: Symbol,
    /// Its name for the outside (TYP-67).
    pub(super) outside: Symbol,
    /// Its place.
    pub(super) node: NodeId,
}

/// The name of a part of a variant.
#[derive(Clone, Copy)]
pub(super) struct Label {
    pub(super) name: Symbol,
    /// Its name for the outside (TYP-67).
    pub(super) outside: Symbol,
}

/// What a variant contains.
pub(super) struct Parts {
    /// The name of the variant.
    pub(super) variant: Symbol,
    /// Its name for the outside (TYP-67).
    pub(super) outside: Symbol,
    /// The names of the parts, if they have any.
    pub(super) labels: Option<Vec<Label>>,
    /// The place of each part.
    pub(super) nodes: Vec<NodeId>,
    /// The names outside that it is read from.
    pub(super) takes: Takes,
    /// Whether a part names the type itself, so that a value of it can be inside.
    pub(super) has_itself: bool,
}

impl Label {
    fn of(field: &Field, style: Option<NameStyle>, symbols: &SymbolTable) -> Self {
        Self {
            name: field.name,
            outside: field.outside(style, symbols),
        }
    }
}

impl Parts {
    fn new(
        variant: &Variant,
        ty: ItemId,
        style: Option<NameStyle>,
        lowering: &Lowering<'_>,
    ) -> Self {
        let symbols = lowering.names.program.symbols;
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
                {
                    let labels = fields.iter();
                    let labels = labels.map(|field| Label::of(field, style, symbols));
                    Some(labels.collect())
                },
                fields.iter().map(|field| field.node).collect(),
            ),
        };
        Self {
            variant: variant.name,
            outside: variant.outside(style, symbols),
            labels,
            nodes,
            takes: variant.takes.unwrap_or(Takes::OneName),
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
    /// What the trait knows about the outside.
    pub(super) outside: Outside,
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
        outside: Outside,
        node: NodeId,
    ) -> Option<Self> {
        let of = derivation.of?;
        Some(Self {
            outside,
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
    /// The variables for the parameters of the function.
    fn parameters(&mut self) -> Vec<LocalId> {
        let mut names = match self.function {
            DerivedFunction::Read => vec![self.symbols.intern("reader")],
            DerivedFunction::Write => {
                vec![self.symbols.intern("self"), self.symbols.intern("writer")]
            }
            DerivedFunction::Main
            | DerivedFunction::Shape
            | DerivedFunction::Parts
            | DerivedFunction::Hash => signature::parameters(self.of, self.symbols),
        };
        if self.function == DerivedFunction::Hash {
            // It is about one value, and `compare` about two.
            names.truncate(1);
        }
        names.into_iter().map(|name| self.local(name)).collect()
    }

    /// No code, because of a mistake in the type.
    fn wrong(mut self, lowering: Lowering<'_>, error: ErrorReported) -> Body {
        let nothing = self.add(Expr::Error(error), self.node);
        self.finish(lowering, Vec::new(), nothing)
    }

    /// The code of the function, whose parts are written.
    fn finish(self, lowering: Lowering<'_>, parameters: Vec<LocalId>, value: ExprId) -> Body {
        Body {
            expressions: self.expressions,
            patterns: self.patterns,
            types: lowering.types,
            locals: self.locals,
            parameters,
            value,
            piped: Vec::new(),
            is_whole: true,
            author: Author::Deriving,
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
            let label = label.map_or_else(
                || position.to_string(),
                |label| self.symbols.text(label.name),
            );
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
            .map(|(label, pattern)| FieldPattern {
                name: label.name,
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
