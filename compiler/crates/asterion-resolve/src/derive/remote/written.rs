//! The declarations that `deriving (Remote)` writes for an effect (PRG-20).
//!
//! They are written as text, as a person would write them, and parsed, so that every later step
//! treats them like any other code. Each part of the text that stands for a part of the effect
//! remembers where that part is, so that a message about it points there, and everything else
//! points at `Remote`.

use std::sync::Arc;

use asterion_span::{ItemId, TextRange, TextSize};
use asterion_spec::deriving;
use asterion_syntax::SyntaxKind;
use asterion_syntax::ast::{self, AstNode};

use crate::derive::declarations;
use crate::derive::remote::rules::{self, Operation};
use crate::derive::remote::short::ApiFunction;
use crate::derive::remote::streams::Answer;
use crate::derive::signature::AfterDeriving;
use crate::source_map::{self, Declaration, Ids, Parent};

/// The module of the library that `name` stands for in the written code.
pub(crate) fn library_module(name: &str) -> Option<&'static str> {
    let mut modules = deriving::NAMED_BY_REMOTE.iter();
    modules
        .find(|known| known.name == name)
        .map(|known| known.module)
}

/// Where the code that `deriving (Remote)` wrote comes from.
#[derive(Debug)]
pub(crate) struct Origin {
    /// The effect.
    pub(crate) effect: ItemId,
    /// `Remote` after `deriving`.
    pub(crate) place: TextRange,
    parts: Vec<Part>,
}

/// A part of the written code that stands for a part of the effect.
#[derive(Debug)]
struct Part {
    written: TextRange,
    source: TextRange,
    kind: PartKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PartKind {
    /// The text of the effect, character by character, such as the type of a parameter.
    Copy,
    /// Code that does what this part of the effect says, such as the clause of an operation.
    StandsFor,
}

impl Origin {
    /// Where a part of the written code is in the file.
    pub(crate) fn source_of(&self, range: TextRange) -> TextRange {
        match self.innermost(range) {
            Some(part) if part.kind == PartKind::Copy => {
                let start = part.source.start() + (range.start() - part.written.start());
                TextRange::at(start, range.len())
            }
            Some(part) => part.source,
            None => self.place,
        }
    }

    /// Whether a part of the written code is a copy of the effect, where names mean what they mean
    /// in the module.
    pub(crate) fn is_copied(&self, range: TextRange) -> bool {
        self.innermost(range)
            .is_some_and(|part| part.kind == PartKind::Copy)
    }

    fn innermost(&self, range: TextRange) -> Option<&Part> {
        let around = self.parts.iter();
        let around = around.filter(|part| part.written.contains_range(range));
        around.min_by_key(|part| part.written.len())
    }
}

/// The declarations that `deriving (Remote)` writes for `item`, with the implementations that
/// their own `deriving` writes.
pub(crate) fn declarations(
    item: &ast::Item,
    id: ItemId,
    api: ApiFunction,
    ids: &mut Ids<'_>,
) -> Vec<Declaration> {
    let ast::Item::Effect(effect) = item else {
        return Vec::new();
    };
    let Some((text, origin)) = written(effect, id, api) else {
        return Vec::new();
    };
    let origin = Arc::new(origin);
    let parsed = asterion_syntax::parse(&text);
    let Some(file) = ast::SourceFile::cast(parsed.syntax()) else {
        return Vec::new();
    };
    let effect = ids.symbols.text(id.name);
    let mut found = Vec::new();
    for item in file.items() {
        let name = source_map::identity(&item);
        // The functions are found by the name of the effect only (EXP-40).
        let name = match item {
            ast::Item::Fn(_) => format!("{effect}.{name}"),
            ast::Item::TypeDecl(_)
            | ast::Item::BuiltInType(_)
            | ast::Item::Trait(_)
            | ast::Item::Impl(_)
            | ast::Item::Effect(_)
            | ast::Item::Const(_)
            | ast::Item::Test(_)
            | ast::Item::Extern(_) => name,
        };
        let id = ids.next(&name);
        if let ast::Item::Impl(block) = &item {
            let parent = Parent::Impl(id, block.clone());
            found.extend(source_map::with_functions(item, &parent, ids));
            continue;
        }
        // The written code has no name for several traits.
        let derived = declarations::derived(&item, id, ids, &AfterDeriving::default());
        found.push(Declaration {
            id,
            syntax: item,
            parent: Parent::File,
            members: Vec::new(),
            origin: None,
        });
        found.extend(derived);
    }
    for declaration in &mut found {
        declaration.origin = Some(Arc::clone(&origin));
    }
    found
}

/// The text of what `deriving (Remote)` writes for `effect`, and where its parts come from. `None`
/// without `Remote`, or when nothing can be written, which the effect reports. The short forms
/// are written only next to a function `api`.
fn written(effect: &ast::Effect, id: ItemId, api: ApiFunction) -> Option<(String, Origin)> {
    let place = rules::remote_after_deriving(effect)?;
    let has_errors = effect
        .syntax()
        .descendants()
        .any(|node| node.kind() == SyntaxKind::Error);
    if has_errors || effect.generics().is_some() {
        return None;
    }
    let all = rules::operations(effect);
    let operations: Vec<_> = all.iter().filter(|operation| operation.is_sent()).collect();
    if operations.is_empty() {
        return None;
    }
    let mut writer = Writer {
        text: String::new(),
        parts: Vec::new(),
        effect: effect.name()?.text().to_owned(),
        visibility: effect
            .visibility()
            .map(|visibility| format!("{} ", visibility.syntax().text()))
            .unwrap_or_default(),
    };
    writer.calls(&operations);
    writer.call_trait(&operations);
    writer.through(&all);
    writer.serve(&operations);
    if api == ApiFunction::Declared {
        writer.short_forms();
    }
    let origin = Origin {
        effect: id,
        place: place.text_range(),
        parts: writer.parts,
    };
    Some((writer.text, origin))
}

pub(crate) struct Writer {
    text: String,
    parts: Vec<Part>,
    /// The name of the effect.
    pub(crate) effect: String,
    /// `pub ` if the effect is public.
    pub(crate) visibility: String,
}

impl Writer {
    pub(crate) fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn end(&self) -> TextSize {
        TextSize::of(self.text.as_str())
    }

    /// Copies a part of the effect.
    fn copy(&mut self, text: &str, source: TextRange) {
        let start = self.end();
        self.push(text);
        self.parts.push(Part {
            written: TextRange::new(start, self.end()),
            source,
            kind: PartKind::Copy,
        });
    }

    /// Writes code that stands for a part of the effect.
    fn stand_for(&mut self, source: TextRange, write: impl FnOnce(&mut Self)) {
        let start = self.end();
        write(self);
        self.parts.push(Part {
            written: TextRange::new(start, self.end()),
            source,
            kind: PartKind::StandsFor,
        });
    }

    /// `List { query: String }`, or `List { query: argument_1 }` for a pattern or a value.
    fn variant(&mut self, operation: &Operation, typed: Typed) {
        let name = operation.name.text_range();
        self.stand_for(name, |writer| writer.push(&operation.variant));
        if operation.parameters.is_empty() {
            return;
        }
        self.push(" { ");
        for (position, parameter) in operation.parameters.iter().enumerate() {
            if position > 0 {
                self.push(", ");
            }
            self.copy(parameter.name.text(), parameter.name.text_range());
            self.push(": ");
            match typed {
                Typed::Types => {
                    let ty = parameter.ty.syntax();
                    self.copy(&ty.text().to_string(), ty.text_range());
                }
                Typed::Arguments => self.push(&argument(position)),
                Typed::Ignored => self.push("_"),
            }
        }
        self.push(" }");
    }

    fn calls(&mut self, operations: &[&Operation]) {
        let effect = self.effect.clone();
        self.push(&format!(
            "/// The operations of `{effect}` as data, written by `deriving (Remote)`.\n{}type \
             {effect}Call =\n",
            self.visibility
        ));
        for operation in operations {
            self.push("  | ");
            self.stand_for(operation.name.text_range(), |writer| {
                writer.variant(operation, Typed::Types);
            });
            self.push("\n");
        }
        self.push(
            "  deriving (Eq, Debug, Encode(tag: \"type\"), Decode(tag: \"type\", unknown: Ignored))\n\n",
        );
    }

    /// The implementation of `calling.Call`, which says which calls give a stream (PRG-24), so that
    /// `calling.answer` refuses them before the service's code runs, and which operations only read
    /// (PRG-21).
    fn call_trait(&mut self, operations: &[&Operation]) {
        let effect = self.effect.clone();
        self.push(&format!("impl calling.Call for {effect}Call {{"));
        let has_streams = operations
            .iter()
            .any(|operation| operation.answer == Answer::Values);
        let reads: Vec<_> = operations
            .iter()
            .filter(|operation| operation.only_reads)
            .collect();
        if !has_streams && reads.is_empty() {
            self.push("}\n\n");
            return;
        }
        self.push("\n");
        if has_streams {
            self.gives_stream(operations);
        }
        if !reads.is_empty() {
            self.push("  fn reads(operation: String) -> Bool {\n    ");
            for (position, operation) in reads.into_iter().enumerate() {
                if position > 0 {
                    self.push(" || ");
                }
                let name = operation.wire_name();
                self.stand_for(operation.name.text_range(), |writer| {
                    writer.push(&format!("operation == \"{name}\""));
                });
            }
            self.push("\n  }\n");
        }
        self.push("}\n\n");
    }

    fn gives_stream(&mut self, operations: &[&Operation]) {
        let effect = self.effect.clone();
        self.push("  fn gives_stream(local self) -> Bool {\n    match self {\n");
        for operation in operations {
            self.push(&format!("      {effect}Call"));
            self.push(".");
            self.variant(operation, Typed::Ignored);
            let gives = operation.answer == Answer::Values;
            self.push(&format!(" => {gives}\n"));
        }
        self.push("    }\n  }\n");
    }

    fn through(&mut self, operations: &[Operation]) {
        let effect = self.effect.clone();
        // The type parameters must not hide the effect.
        let (value, rest) = if effect == "T" || effect == "E" {
            ("Value", "Rest")
        } else {
            ("T", "E")
        };
        self.push(&format!(
            "/// Runs `body` with each operation of `{effect}` sent as a call with `send`, written \
             by `deriving (Remote)`.\n{}fn through[{value}, {rest}](\n  send: fn({effect}Call) \
             -> calling.Answer does (Fail[remote.CallProblem], {rest}),\n  body: fn() -> {value} \
             does ({effect}, {rest}),\n) -> {value} does Fail[remote.CallProblem], {rest} {{\n  \
             handle body() {{\n",
            self.visibility
        ));
        for operation in operations {
            self.push("    ");
            self.stand_for(operation.name.text_range(), |writer| {
                writer.clause(operation);
            });
            self.push("\n");
        }
        self.push("  }\n}\n\n");
    }

    /// `Notes.list(argument_1) => resume(calling.value(send(NotesCall.List { query: argument_1 })?)?)`
    fn clause(&mut self, operation: &Operation) {
        let count = operation.parameters.len();
        let arguments = if operation.is_sent() {
            (0..count).map(argument).collect::<Vec<_>>()
        } else {
            vec!["_".to_owned(); count]
        };
        let effect = self.effect.clone();
        let name = operation.name.text();
        self.push(&format!("{effect}.{name}({}) => ", arguments.join(", ")));
        if !operation.is_sent() {
            // The effect reports why the operation cannot be sent.
            self.push("panic(\"\")");
            return;
        }
        self.push("resume(");
        let reads = match operation.answer {
            Answer::Value => "value",
            Answer::Outcome => "outcome",
            Answer::Values => "feed",
        };
        self.stand_for(operation.result, |writer| {
            writer.push(&format!("calling.{reads}(send({effect}Call"));
            writer.push(".");
            writer.variant(operation, Typed::Arguments);
            writer.push(")?)?");
        });
        self.push(")");
    }

    fn serve(&mut self, operations: &[&Operation]) {
        let effect = self.effect.clone();
        self.push(&format!(
            "/// Performs the operation of `call`, and gives its answer, written by `deriving \
             (Remote)`.\n{}fn serve(call: {effect}Call) -> calling.Answer does {effect} {{\n  match \
             call {{\n",
            self.visibility
        ));
        for operation in operations {
            self.push("    ");
            self.stand_for(operation.name.text_range(), |writer| {
                writer.branch(operation);
            });
            self.push("\n");
        }
        self.push("  }\n}\n\n");
    }

    /// `NotesCall.Add { input: argument_1 } => calling.reply_failing(fn() Notes.add(argument_1)?)`
    fn branch(&mut self, operation: &Operation) {
        let effect = self.effect.clone();
        self.push(&format!("{effect}Call"));
        self.push(".");
        self.variant(operation, Typed::Arguments);
        let arguments: Vec<_> = (0..operation.parameters.len()).map(argument).collect();
        let call = format!(
            "{effect}.{}({})",
            operation.name.text(),
            arguments.join(", ")
        );
        self.push(" => ");
        self.stand_for(operation.result, |writer| {
            let reply = match operation.answer {
                Answer::Value => format!("calling.reply({call})"),
                Answer::Outcome => format!("calling.reply_failing(fn() {call}?)"),
                Answer::Values => format!("calling.reply_feed({call})"),
            };
            writer.push(&reply);
        });
    }
}

/// What the fields of a variant are written with.
#[derive(Clone, Copy)]
enum Typed {
    Types,
    Arguments,
    /// `_` for every field, as in a pattern that only asks for the variant.
    Ignored,
}

/// The name of the variable for the argument at `position`. The written code has no other variable
/// with such a name.
fn argument(position: usize) -> String {
    format!("argument_{}", position + 1)
}
