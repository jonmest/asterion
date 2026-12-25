//! Writes messages as records, `enum`s as sum types, and what the library needs of them.

use std::fmt::Write as _;

use super::module::{self, Writer};
use crate::files::{self, Form};
use crate::names;
use crate::read::tree::{Enum, EnumValue, Field, File, Kind, Message, Plain};

/// A message and where it is.
struct Placed<'file> {
    file: &'file File,
    message: &'file Message,
    /// Its whole name.
    whole: String,
    /// Its name in the module.
    name: String,
    /// The names of its fields and of its `oneof`s in the record.
    fields: Vec<String>,
    choices: Vec<String>,
}

/// The messages of a file, each before those inside of it, and its `enum`s with their whole names.
struct Inside<'file> {
    messages: Vec<(String, &'file Message)>,
    enums: Vec<(String, &'file Enum)>,
}

fn all(file: &File) -> Inside<'_> {
    let mut all = Inside {
        messages: Vec::new(),
        enums: Vec::new(),
    };
    add(&file.package, (&file.messages, &file.enums), &mut all);
    all
}

fn add<'file>(outer: &str, inside: (&'file [Message], &'file [Enum]), all: &mut Inside<'file>) {
    let (messages, enums) = inside;
    let own = messages.iter().filter(|message| !message.is_entry);
    for message in own {
        let whole = files::within(outer, &message.name);
        all.messages.push((whole.clone(), message));
        add(&whole, (&message.messages, &message.enums), all);
    }
    for found in enums {
        all.enums.push((files::within(outer, &found.name), found));
    }
}

/// The values of an `enum`, without other names for the same number.
fn values(found: &Enum) -> Vec<&EnumValue> {
    let mut values: Vec<&EnumValue> = Vec::new();
    for value in &found.values {
        if !values.iter().any(|before| before.number == value.number) {
            values.push(value);
        }
    }
    values
}

/// The entry of the map that a field is, if it is one.
fn entry<'file>(message: &'file Message, whole: &str, field: &Field) -> Option<&'file Message> {
    let Kind::Message(name) = &field.kind else {
        return None;
    };
    let entries = message.messages.iter().filter(|inside| inside.is_entry);
    entries
        .into_iter()
        .find(|inside| files::within(whole, &inside.name) == *name)
}

impl Writer<'_> {
    /// Writes the types of the messages and `enum`s of a file.
    pub(super) fn messages(&mut self, file: &File) {
        let all = all(file);
        for (whole, message) in &all.messages {
            let placed = self.placed(file, whole, message);
            self.record(&placed);
            for place in 0..message.choices.len() {
                self.choice(&placed, place);
            }
        }
        for (whole, found) in &all.enums {
            let name = self.type_name(whole);
            self.sum(&name, found);
        }
    }

    /// Writes the implementations for the messages and `enum`s of a file.
    pub(super) fn implementations(&mut self, file: &File) {
        let all = all(file);
        for (whole, message) in &all.messages {
            let placed = self.placed(file, whole, message);
            self.implementation(&placed);
        }
        for (whole, found) in &all.enums {
            let name = self.type_name(whole);
            self.numbers(&name, found);
        }
    }

    fn placed<'file>(
        &self,
        file: &'file File,
        whole: &str,
        message: &'file Message,
    ) -> Placed<'file> {
        let given = message.fields.iter().map(|field| &field.name);
        let given = given.chain(message.choices.iter().map(|choice| &choice.name));
        let given = given.map(|name| names::snake(name));
        let mut fields = names::different(given, ["unknown".to_owned()]);
        let choices = fields.split_off(message.fields.len());
        Placed {
            file,
            message,
            whole: whole.to_owned(),
            name: self.type_name(whole),
            fields,
            choices,
        }
    }

    fn record(&mut self, placed: &Placed<'_>) {
        self.line("");
        self.comment(&placed.message.comment, &[]);
        self.line(&format!("pub type {} = {{", placed.name));
        let mut written: Option<usize> = None;
        for (field, name) in placed.message.fields.iter().zip(&placed.fields) {
            if let Some(place) = field.choice {
                // The fields of a `oneof` are one field, where the first of them is.
                if written.is_none_or(|last| last < place) {
                    written = Some(place);
                    let comment = placed.message.choices.get(place);
                    let comment = comment.map(|choice| choice.comment.clone());
                    self.comment(&comment.unwrap_or_default(), &[]);
                    let name = placed.choices.get(place).cloned().unwrap_or_default();
                    let ty = self.choice_name(placed, place);
                    self.line(&format!("  {name}: Option[{ty}],"));
                }
                continue;
            }
            self.comment(&field.comment, &notes(field));
            let ty = self.field_type(placed, field);
            self.line(&format!("  {name}: {ty},"));
        }
        self.line("  /// The fields that the program does not know.");
        self.line("  unknown: proto.Unknown,");
        self.line("} deriving (Eq, Debug)");
    }

    /// The type of a field of the record.
    fn field_type(&self, placed: &Placed<'_>, field: &Field) -> String {
        if let Some(entry) = entry(placed.message, &placed.whole, field) {
            let types: Vec<String> = entry
                .fields
                .iter()
                .map(|part| self.kind_type(&part.kind))
                .collect();
            return format!("Map[{}]", types.join(", "));
        }
        let ty = self.kind_type(&field.kind);
        match files::form(placed.file, field) {
            Form::One | Form::Required => ty,
            Form::Optional => format!("Option[{ty}]"),
            Form::Repeated { .. } => format!("Array[{ty}]"),
        }
    }

    fn kind_type(&self, kind: &Kind) -> String {
        match kind {
            Kind::Plain(plain) => plain.type_name().to_owned(),
            Kind::Written(name) | Kind::Message(name) | Kind::Enum(name) | Kind::Group(name) => {
                self.type_name(name)
            }
        }
    }

    /// What the type of a `oneof` is called.
    fn choice_name(&self, placed: &Placed<'_>, place: usize) -> String {
        let choices = &placed.message.choices;
        let given = choices
            .iter()
            .map(|choice| format!("{}{}", placed.name, names::of_type(&choice.name)));
        let types = all(placed.file).messages;
        let types = types.iter().map(|(whole, _)| self.type_name(whole));
        names::different(given, types.collect::<Vec<_>>())
            .get(place)
            .cloned()
            .unwrap_or_default()
    }

    /// The fields of a `oneof`, with the names of their variants.
    fn variants<'file>(placed: &Placed<'file>, place: usize) -> Vec<(String, &'file Field)> {
        let of_choice = |field: &&Field| field.choice == Some(place);
        let fields: Vec<&Field> = placed.message.fields.iter().filter(of_choice).collect();
        let given = fields.iter().map(|field| names::of_variant(&field.name));
        let given = names::different(given, []);
        given.into_iter().zip(fields).collect()
    }

    fn choice(&mut self, placed: &Placed<'_>, place: usize) {
        let name = self.choice_name(placed, place);
        self.line("");
        if let Some(choice) = placed.message.choices.get(place) {
            let choice = names::snake(&choice.name);
            let text = format!("What `{choice}` of `{}` can be.", placed.name);
            self.comment(&[text], &[]);
        }
        self.line(&format!("pub type {name} ="));
        for (variant, field) in Self::variants(placed, place) {
            self.comment(&field.comment, &notes(field));
            let ty = self.kind_type(&field.kind);
            self.line(&format!("  | {variant}({ty})"));
        }
        self.line("  deriving (Eq, Debug)");
    }

    fn sum(&mut self, name: &str, found: &Enum) {
        let values = values(found);
        self.line("");
        self.comment(&found.comment, &[]);
        self.line(&format!("pub type {name} ="));
        for (variant, value) in names::variants(found, &values).iter().zip(values) {
            self.comment(&value.comment, &[]);
            self.line(&format!("  | {variant}"));
        }
        self.line("  /// A number that this program does not know.");
        self.line("  | Other(i32)");
        self.line("  deriving (Eq, Debug)");
    }

    fn numbers(&mut self, name: &str, found: &Enum) {
        let values = values(found);
        let variants = names::variants(found, &values);
        let mut to = String::new();
        let mut from = String::new();
        for (variant, value) in variants.iter().zip(values) {
            let pattern = self.pattern(name, variant);
            writeln!(to, "      {pattern} => {}", value.number).ok();
            writeln!(from, "      {} => {name}.{variant}", value.number).ok();
        }
        let other = self.pattern(name, "Other");
        writeln!(
            self.out,
            "\nimpl proto.Enumeration for {name} {{\n  fn number(self) -> i32 {{\n    match self \
             {{\n{to}      {other}(number) => number\n    }}\n  }}\n  fn from_number(number: i32) -> \
             {name} {{\n    match number {{\n{from}      _ => {name}.Other(number)\n    }}\n  \
             }}\n}}"
        )
        .ok();
    }

    fn implementation(&mut self, placed: &Placed<'_>) {
        let name = &placed.name;
        let mut empty = String::new();
        let mut write = String::new();
        let mut read = String::new();
        let mut done: Option<usize> = None;
        for (field, field_name) in placed.message.fields.iter().zip(&placed.fields) {
            if let Some(place) = field.choice {
                if done.is_none_or(|last| last < place) {
                    done = Some(place);
                    let name = placed.choices.get(place).cloned().unwrap_or_default();
                    writeln!(empty, "      {name}: None,").ok();
                    self.choice_code(placed, place, &name, (&mut write, &mut read));
                }
                continue;
            }
            let code = self.field_code(placed, field, field_name);
            writeln!(empty, "      {field_name}: {},", code.empty).ok();
            writeln!(write, "      {},", code.write).ok();
            writeln!(read, "      {field_name}: {},", code.read).ok();
        }
        writeln!(
            self.out,
            "\nimpl proto.ProtoMessage for {name} {{\n  fn full_name() -> String {{ \"{}\" }}\n  fn \
             file() -> coding.File {{ {} }}\n  fn empty() -> {name} {{\n    {name} {{\n{empty}      \
             unknown: proto.no_unknown(),\n    }}\n  }}\n  fn to_fields(self) -> \
             Array[coding.Field] {{\n    coding.fields([\n{write}    ], self.unknown)\n  }}\n  fn \
             from_fields(read: coding.Fields) -> {name} does Fail[encoding.DecodeError] {{\n    {name} \
             {{\n{read}      unknown: read.read_unknown(),\n    }}\n  }}\n}}",
            placed.whole,
            module::description_of(&placed.file.path),
        )
        .ok();
    }

    fn choice_code(
        &self,
        placed: &Placed<'_>,
        place: usize,
        name: &str,
        code: (&mut String, &mut String),
    ) {
        let (write, read) = code;
        let ty = self.choice_name(placed, place);
        let variants = Self::variants(placed, place);
        let numbers: Vec<String> = variants
            .iter()
            .map(|(_, field)| field.number.to_string())
            .collect();
        writeln!(write, "      match self.{name} {{\n        None => []").ok();
        let all = numbers.join(", ");
        writeln!(read, "      {name}: match read.read_which([{all}]) {{").ok();
        for (variant, field) in variants {
            let number = field.number;
            let kind = kind_code(&field.kind);
            let pattern = self.pattern(&ty, &variant);
            writeln!(
                write,
                "        Some({pattern}(value)) => coding.always({number}, {kind}, value)"
            )
            .ok();
            // The parts of a message become one, but not over another field of the choice.
            let is_message = matches!(
                field.kind,
                Kind::Message(_) | Kind::Written(_) | Kind::Group(_)
            );
            let value = if is_message && numbers.len() > 1 {
                let own = number.to_string();
                let others: Vec<&str> = numbers
                    .iter()
                    .filter(|other| **other != own)
                    .map(String::as_str)
                    .collect();
                let others = others.join(", ");
                format!("read.read_chosen({number}, [{others}], {kind})?")
            } else {
                format!("read.read_one({number}, {kind})?")
            };
            writeln!(read, "        {number} => Some({ty}.{variant}({value}))").ok();
        }
        writeln!(write, "      }},").ok();
        writeln!(read, "        _ => None\n      }},").ok();
    }

    /// How a variant is written in a pattern: with its type if a type has the same name.
    fn pattern(&self, ty: &str, variant: &str) -> String {
        if self.types.has(variant) {
            format!("{ty}.{variant}")
        } else {
            variant.to_owned()
        }
    }

    /// What a field is in the three functions of its message.
    fn field_code(&self, placed: &Placed<'_>, field: &Field, name: &str) -> Code {
        let number = field.number;
        if let Some(entry) = entry(placed.message, &placed.whole, field) {
            let kinds: Vec<String> = entry
                .fields
                .iter()
                .map(|part| kind_code(&part.kind))
                .collect();
            let kinds = kinds.join(", ");
            return Code {
                empty: "Map.new()".to_owned(),
                write: format!("coding.map({number}, {kinds}, self.{name})"),
                read: format!("read.read_map({number}, {kinds})?"),
            };
        }
        let kind = kind_code(&field.kind);
        let (write, read) = match files::form(placed.file, field) {
            Form::One => ("one", "read_one"),
            Form::Optional => ("optional", "read_optional"),
            Form::Required => ("always", "read_required"),
            Form::Repeated { is_packed: true } => ("packed", "read_repeated"),
            Form::Repeated { is_packed: false } => ("repeated", "read_repeated"),
        };
        Code {
            empty: match files::form(placed.file, field) {
                Form::One | Form::Required => self.empty(&field.kind),
                Form::Optional => "None".to_owned(),
                Form::Repeated { .. } => "[]".to_owned(),
            },
            write: format!("coding.{write}({number}, {kind}, self.{name})"),
            read: format!("read.{read}({number}, {kind})?"),
        }
    }

    /// What a field of this kind is without being there.
    fn empty(&self, kind: &Kind) -> String {
        match kind {
            Kind::Plain(Plain::Bool) => "false".to_owned(),
            Kind::Plain(Plain::String) => "\"\"".to_owned(),
            Kind::Plain(Plain::Bytes) => "[]".to_owned(),
            Kind::Plain(Plain::Double | Plain::Float) => "0.0".to_owned(),
            Kind::Plain(_) => "0".to_owned(),
            Kind::Enum(name) => format!("{}.from_number(0)", self.type_name(name)),
            Kind::Written(name) | Kind::Message(name) | Kind::Group(name) => {
                format!("{}.empty()", self.type_name(name))
            }
        }
    }
}

/// What a field is in `empty`, `to_fields`, and `from_fields`.
struct Code {
    empty: String,
    write: String,
    read: String,
}

/// The kind of a field in `std/encoding/proto/coding`.
fn kind_code(kind: &Kind) -> String {
    match kind {
        Kind::Plain(plain) => format!("coding.{}", plain.name()),
        Kind::Enum(_) => "coding.enumeration()".to_owned(),
        Kind::Group(_) => "coding.group()".to_owned(),
        Kind::Written(_) | Kind::Message(_) => "coding.message()".to_owned(),
    }
}

/// What is said about a field besides its comment.
fn notes(field: &Field) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(default) = &field.options.default {
        notes.push(format!(
            "Without it, the value is `{}`.",
            default.escape_debug()
        ));
    }
    if field.options.is_deprecated {
        notes.push("Do not use it any more: it is there for older programs.".to_owned());
    }
    notes
}
