//! The code of derived `Arguments` (PRG-52): a reader that has a description of each field with the
//! comment above it, and a closure that makes the value.

use asterion_span::{ItemId, NodeId, Symbol, SymbolTable, UnorderedMap};
use asterion_spec::library::paths::ARGS_READER;
use asterion_syntax::ast::{self, AstNode};

use crate::code::pattern_tree::{Pattern, Sign};
use crate::code::tree::{
    Argument, ClosureParameter, Expr, ExprId, FieldValue, Literal, LocalId, Statement,
};
use crate::derive::code::{Definition, Parts, RecordField, Writer};
use crate::derive::signature;
use crate::modules::names::{Constructor, Names};

/// What the code uses of `std/system/args`.
pub(super) struct Args {
    part: ItemId,
    described: ItemId,
    take: ItemId,
    record: ItemId,
    variant: ItemId,
    choice: ItemId,
    unknown: ItemId,
    /// The module of the type.
    module: String,
}

impl Args {
    pub(super) fn find(names: &Names<'_>, ty: ItemId) -> Option<Self> {
        let find = |name| signature::in_library(names, ARGS_READER, name);
        Some(Self {
            part: find("part")?,
            described: find("described")?,
            take: find("take")?,
            record: find("record")?,
            variant: find("variant")?,
            choice: find("choice")?,
            unknown: find("unknown")?,
            module: names.program.modules.path_of(ty.file).unwrap_or_default(),
        })
    }
}

/// The comments above a type and its parts.
struct Comments {
    own: String,
    /// Those of the fields of a record, and of the variants of a sum type.
    parts: UnorderedMap<Symbol, String>,
    /// Those of the named fields of variants, by the names of both.
    inside: UnorderedMap<(Symbol, Symbol), String>,
}

impl Comments {
    fn of(item: &ast::TypeDecl, symbols: &SymbolTable) -> Self {
        let mut comments = Self {
            own: asterion_syntax::documentation(item.syntax()),
            parts: UnorderedMap::default(),
            inside: UnorderedMap::default(),
        };
        let fields = |list: Option<ast::FieldList>| {
            let fields = list.into_iter().flat_map(|list| list.fields());
            fields.filter_map(|field| {
                let name = symbols.intern(field.name()?.text());
                Some((name, asterion_syntax::documentation(field.syntax())))
            })
        };
        for (name, comment) in fields(item.fields()) {
            comments.parts.insert(name, comment);
        }
        for variant in item.variants() {
            let Some(name) = variant.name() else { continue };
            let name = symbols.intern(name.text());
            let comment = asterion_syntax::documentation(variant.syntax());
            comments.parts.insert(name, comment);
            for (field, comment) in fields(variant.fields()) {
                comments.inside.insert((name, field), comment);
            }
        }
        comments
    }
}

/// A field, and the variable that holds its description.
struct Described {
    name: Symbol,
    /// The name in the code and the one outside. Both are empty for what a variant holds without a name.
    in_code: String,
    text: String,
    local: LocalId,
    node: NodeId,
}

impl Writer<'_> {
    /// The reader of a type:
    ///
    /// ```text
    /// let part_port = args.part("port", "port", "The port.")
    /// args.record("main.Options", "Serves.", [args.described(part_port)], fn(given) Options {
    ///   port: args.take(part_port, given),
    /// })
    /// ```
    pub(super) fn reader(
        &mut self,
        definition: &Definition,
        item: &ast::TypeDecl,
        args: &Args,
    ) -> ExprId {
        let comments = &Comments::of(item, self.symbols);
        let mut statements = Vec::new();
        let own = self.string(&comments.own);
        let value = match definition {
            Definition::Record(fields) => return self.reader_of_record(fields, comments, args),
            Definition::Variants(all) => {
                let name = self.local(self.symbols.intern("name"));
                let given = self.local(self.symbols.intern("given"));
                let mut variants = Vec::new();
                let mut arms = Vec::new();
                for variant in all {
                    let parts = self.parts_of(variant, comments, args, &mut statements);
                    variants.push(self.described_variant(variant, &parts, comments, args));
                    let literal = Literal::String(variant.outside);
                    let pattern = self.pattern(Pattern::Literal(Sign::Plus, literal));
                    arms.push((pattern, self.made_variant(variant, &parts, given, args)));
                }
                let other = self.local(self.symbols.intern("other"));
                let pattern = self.pattern(Pattern::Variable(other, None));
                let other = self.read(other);
                arms.push((pattern, self.call_function(args.unknown, &[other])));
                let chosen = self.read(name);
                let value = self.choose(chosen, arms);
                let make = self.closure(&[name, given], value);
                let variants = self.array(variants);
                let name_of = self.name_of_variant(all);
                self.call_function(args.choice, &[own, variants, make, name_of])
            }
        };
        self.after(statements, value)
    }

    /// `{ statements; value }`
    fn after(&mut self, statements: Vec<Statement>, value: ExprId) -> ExprId {
        let statements = statements.into();
        let block = Expr::Block {
            statements,
            value: Some(value),
        };
        self.add(block, self.node)
    }

    /// The reader of a record.
    fn reader_of_record(
        &mut self,
        fields: &[RecordField],
        comments: &Comments,
        args: &Args,
    ) -> ExprId {
        let mut statements = Vec::new();
        let own = self.string(&comments.own);
        let mut parts = Vec::new();
        for RecordField {
            name,
            outside,
            node,
        } in fields.iter().copied()
        {
            let comment = comments.parts.get(&name).map_or("", String::as_str);
            let text = self.symbols.text(outside);
            let local = self.local(self.symbols.intern(&format!("part_{text}")));
            let part = Described {
                name,
                in_code: self.symbols.text(name),
                text,
                local,
                node,
            };
            statements.push(self.part(&part, comment, args));
            parts.push(part);
        }
        let described = self.descriptions(&parts, args);
        let given = self.local(self.symbols.intern("given"));
        let value = self.made(Constructor::Type(self.ty), Some(&parts), given, args);
        let make = self.closure(&[given], value);
        let of = format!("{}.{}", args.module, self.symbols.text(self.ty.name));
        let of = self.string(&of);
        let value = self.call_function(args.record, &[of, own, described, make]);
        self.after(statements, value)
    }

    /// `fn(value) match value { Always => "Always", .. }`
    fn name_of_variant(&mut self, all: &[Parts]) -> ExprId {
        let mut arms = Vec::new();
        for variant in all {
            let inside = variant.nodes.iter();
            let inside = inside.map(|_| self.pattern(Pattern::Wildcard)).collect();
            let pattern = self.fitting(variant, inside);
            let name = self.literal(Literal::String(variant.outside));
            arms.push((pattern, name));
        }
        let value = self.local(self.symbols.intern("value"));
        let given = self.read(value);
        let name = self.choose(given, arms);
        self.closure(&[value], name)
    }

    /// `let part_port = args.part("port", "port", "The port.")`
    fn part(&mut self, part: &Described, comment: &str, args: &Args) -> Statement {
        let arguments = [
            self.string(&part.in_code),
            self.string(&part.text),
            self.string(comment),
        ];
        // At the field, so that a type without `Arguments` is reported there.
        let function = self.add(Expr::Function(args.part), part.node);
        let value = self.apply(function, &arguments, part.node);
        Statement::Let {
            pattern: self.pattern(Pattern::Variable(part.local, None)),
            annotation: None,
            value,
            otherwise: None,
        }
    }

    /// The descriptions of what a variant holds. What has no name in the code has none here.
    fn parts_of(
        &mut self,
        variant: &Parts,
        comments: &Comments,
        args: &Args,
        statements: &mut Vec<Statement>,
    ) -> Vec<Described> {
        let mut parts = Vec::new();
        for (position, node) in variant.nodes.iter().enumerate() {
            let label = variant.labels.as_ref();
            let label = label.and_then(|labels| labels.get(position)).copied();
            let comment =
                label.and_then(|label| comments.inside.get(&(variant.variant, label.name)));
            let comment = comment.map_or("", String::as_str);
            let text = label.map_or_else(String::new, |label| self.symbols.text(label.outside));
            let of = self.symbols.text(variant.variant);
            let local = format!("part_{of}_{position}");
            let local = self.local(self.symbols.intern(&local));
            let part = Described {
                in_code: label.map_or_else(String::new, |label| self.symbols.text(label.name)),
                name: label.map_or(variant.variant, |label| label.name),
                text,
                local,
                node: *node,
            };
            statements.push(self.part(&part, comment, args));
            parts.push(part);
        }
        parts
    }

    /// `args.variant("Add", "Adds a note.", [args.described(part_Add_0)])`
    fn described_variant(
        &mut self,
        variant: &Parts,
        parts: &[Described],
        comments: &Comments,
        args: &Args,
    ) -> ExprId {
        let name = self.string(&self.symbols.text(variant.outside));
        let comment = comments.parts.get(&variant.variant);
        let comment = self.string(comment.map_or("", String::as_str));
        let parts = self.descriptions(parts, args);
        self.call_function(args.variant, &[name, comment, parts])
    }

    /// `[args.described(part_port)]`
    fn descriptions(&mut self, parts: &[Described], args: &Args) -> ExprId {
        let mut described = Vec::new();
        for part in parts {
            let value = self.read(part.local);
            described.push(self.call_function(args.described, &[value]));
        }
        self.array(described)
    }

    /// The value of a variant.
    fn made_variant(
        &mut self,
        variant: &Parts,
        parts: &[Described],
        given: LocalId,
        args: &Args,
    ) -> ExprId {
        let constructor = Constructor::Variant {
            of: self.ty,
            name: variant.variant,
        };
        if variant.labels.is_some() {
            return self.made(constructor, Some(parts), given, args);
        }
        if parts.is_empty() {
            return self.made(constructor, None, given, args);
        }
        let function = self.add(Expr::Constructor(constructor), self.node);
        let mut arguments = Vec::new();
        for part in parts {
            arguments.push(Argument {
                label: None,
                value: self.taken(part, given, args),
                node: part.node,
            });
        }
        let arguments = arguments.into();
        self.add(
            Expr::Call {
                function,
                arguments,
            },
            self.node,
        )
    }

    /// `Options { port: args.take(part_port, given) }`, or a variant that holds nothing.
    fn made(
        &mut self,
        constructor: Constructor,
        parts: Option<&[Described]>,
        given: LocalId,
        args: &Args,
    ) -> ExprId {
        let Some(parts) = parts else {
            return self.add(Expr::Constructor(constructor), self.node);
        };
        let mut fields = Vec::new();
        for part in parts {
            fields.push(FieldValue {
                name: part.name,
                value: self.taken(part, given, args),
                node: part.node,
            });
        }
        let fields = fields.into();
        self.add(
            Expr::Record {
                constructor,
                fields,
            },
            self.node,
        )
    }

    /// `args.take(part_port, given)`
    fn taken(&mut self, part: &Described, given: LocalId, args: &Args) -> ExprId {
        let arguments = [self.read(part.local), self.read(given)];
        let function = self.add(Expr::Function(args.take), part.node);
        self.apply(function, &arguments, part.node)
    }

    /// `fn(given) value`
    fn closure(&mut self, parameters: &[LocalId], value: ExprId) -> ExprId {
        let mut named = Vec::new();
        for parameter in parameters {
            named.push(ClosureParameter {
                pattern: self.pattern(Pattern::Variable(*parameter, None)),
                annotation: None,
            });
        }
        self.function_of(named, value)
    }
}
