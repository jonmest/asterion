//! The description of a `.proto` file in the form that all tools for Protocol Buffers share: a
//! `FileDescriptorProto`. It has what a tool needs to read and write the messages. Options are left
//! out, because only the tools that they are for know them, and so are imports that only they need.

use crate::files::{self, Files, Form};
use crate::read::tree::{
    Enum, Extension, Field, File, Kind, Label, Message, Method, Presence, Service, Syntax,
};

/// The bytes of a message that is being written.
#[derive(Debug, Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn number(&mut self, number: u32, value: u64) {
        self.varint(u64::from(number) << 3);
        self.varint(value);
    }

    fn text(&mut self, number: u32, value: &str) {
        self.bytes(number, value.as_bytes());
    }

    fn message(&mut self, number: u32, value: &Bytes) {
        self.bytes(number, &value.0);
    }

    fn bytes(&mut self, number: u32, value: &[u8]) {
        self.varint(u64::from(number) << 3 | 2);
        self.varint(u64::try_from(value.len()).unwrap_or(0));
        self.0.extend(value);
    }

    fn varint(&mut self, value: u64) {
        let mut left = value;
        while left >= 128 {
            self.0.push(u8::try_from(left % 128 + 128).unwrap_or(0));
            left /= 128;
        }
        self.0.push(u8::try_from(left).unwrap_or(0));
    }
}

/// The description of a file.
pub(crate) fn file(file: &File, files: &Files) -> Vec<u8> {
    let mut made = Bytes::default();
    made.text(1, &file.path);
    if !file.package.is_empty() {
        made.text(2, &file.package);
    }
    for path in files.used_by(file) {
        made.text(3, path);
    }
    for message in &file.messages {
        made.message(4, &self::message(file, message));
    }
    for found in &file.enums {
        made.message(5, &enumeration(found));
    }
    for found in &file.services {
        made.message(6, &service(found));
    }
    for added in &file.extensions {
        made.message(7, &extension(file, added));
    }
    match file.syntax {
        Syntax::Proto2 => {}
        Syntax::Proto3 => made.text(12, "proto3"),
        Syntax::Edition(year) => {
            made.text(12, "editions");
            // The editions count from 998 for `proto2` on, and 1000 is 2023.
            made.number(14, u64::from(year.saturating_sub(1023)));
        }
    }
    made.0
}

fn message(file: &File, message: &Message) -> Bytes {
    let mut made = Bytes::default();
    made.text(1, &message.name);
    // A field with `optional` in `proto3` is described as the only one of a `oneof` of its own.
    let is_alone = |field: &Field| {
        file.syntax == Syntax::Proto3 && field.label == Label::Optional && field.choice.is_none()
    };
    let mut alone = message.choices.len();
    for found in &message.fields {
        let mut described = field(file, found);
        if is_alone(found) {
            described.number(9, u64::try_from(alone).unwrap_or(0));
            described.number(17, 1);
            alone += 1;
        }
        made.message(2, &described);
    }
    for inside in &message.messages {
        made.message(3, &self::message(file, inside));
    }
    for inside in &message.enums {
        made.message(4, &enumeration(inside));
    }
    for added in &message.extensions {
        made.message(6, &extension(file, added));
    }
    if message.is_entry {
        let mut options = Bytes::default();
        options.number(7, 1);
        made.message(7, &options);
    }
    let names = message.choices.iter().map(|choice| choice.name.clone());
    let alone = message.fields.iter().filter(|field| is_alone(field));
    let names = names.chain(alone.map(|field| format!("_{}", field.name)));
    for name in names {
        let mut choice = Bytes::default();
        choice.text(1, &name);
        made.message(8, &choice);
    }
    made
}

/// The name of a field in JSON: without `_`, and with a capital letter after each.
fn json_name(name: &str) -> String {
    let mut made = String::new();
    let mut is_after = false;
    for letter in name.chars() {
        if letter == '_' {
            is_after = true;
        } else if is_after {
            made.push(letter.to_ascii_uppercase());
            is_after = false;
        } else {
            made.push(letter);
        }
    }
    made
}

/// A field that the file adds to a message, whose name the description has as well.
fn extension(file: &File, extension: &Extension) -> Bytes {
    let mut made = Bytes::default();
    made.text(2, &format!(".{}", extension.of));
    made.0.extend(field(file, &extension.field).0);
    made
}

fn field(file: &File, field: &Field) -> Bytes {
    let mut made = Bytes::default();
    let form = files::form(file, field);
    made.text(1, &field.name);
    made.number(3, u64::from(field.number));
    let is_edition = matches!(file.syntax, Syntax::Edition(_));
    made.number(
        4,
        match form {
            Form::Repeated { .. } => 3,
            Form::Required if !is_edition => 2,
            Form::One | Form::Optional | Form::Required => 1,
        },
    );
    let (number, name) = match &field.kind {
        Kind::Plain(plain) => (plain.number(), None),
        Kind::Group(name) if !is_edition => (10, Some(name)),
        Kind::Message(name) | Kind::Written(name) | Kind::Group(name) => (11, Some(name)),
        Kind::Enum(name) => (14, Some(name)),
    };
    made.number(5, number);
    if let Some(name) = name {
        made.text(6, &format!(".{name}"));
    }
    if let Some(default) = &field.options.default {
        made.text(7, default);
    }
    let options = options(file, field, form);
    if !options.0.is_empty() {
        made.message(8, &options);
    }
    if let Some(choice) = field.choice {
        made.number(9, u64::try_from(choice).unwrap_or(0));
    }
    let name = field.options.json_name.clone();
    made.text(10, &name.unwrap_or_else(|| json_name(&field.name)));
    made
}

fn options(file: &File, field: &Field, form: Form) -> Bytes {
    let mut made = Bytes::default();
    let is_edition = matches!(file.syntax, Syntax::Edition(_));
    if let (Some(is_packed), false) = (field.options.features.is_packed, is_edition) {
        made.number(2, u64::from(is_packed));
    }
    if field.options.is_deprecated {
        made.number(3, 1);
    }
    if is_edition {
        let mut features = Bytes::default();
        let presence = field.options.features.or(file.features).presence;
        match presence {
            None => {}
            Some(Presence::Explicit) => features.number(1, 1),
            Some(Presence::Implicit) => features.number(1, 2),
            Some(Presence::Required) => features.number(1, 3),
        }
        if let Form::Repeated { is_packed } = form {
            features.number(3, if is_packed { 1 } else { 2 });
        }
        if matches!(field.kind, Kind::Group(_)) {
            features.number(5, 2);
        }
        if !features.0.is_empty() {
            made.message(21, &features);
        }
    }
    made
}

fn enumeration(found: &Enum) -> Bytes {
    let mut made = Bytes::default();
    made.text(1, &found.name);
    for value in &found.values {
        let mut described = Bytes::default();
        described.text(1, &value.name);
        described.number(2, i64::from(value.number).cast_unsigned());
        made.message(2, &described);
    }
    if found.has_aliases {
        let mut options = Bytes::default();
        options.number(2, 1);
        made.message(3, &options);
    }
    made
}

fn service(found: &Service) -> Bytes {
    let mut made = Bytes::default();
    made.text(1, &found.name);
    for method in &found.methods {
        made.message(2, &self::method(method));
    }
    made
}

fn method(method: &Method) -> Bytes {
    let mut made = Bytes::default();
    made.text(1, &method.name);
    made.text(2, &format!(".{}", method.request.message));
    made.text(3, &format!(".{}", method.answer.message));
    if method.request.is_stream {
        made.number(5, 1);
    }
    if method.answer.is_stream {
        made.number(6, 1);
    }
    made
}

/// Bytes in base64.
pub(crate) fn base64(bytes: &[u8]) -> String {
    let letters: Vec<char> = ('A'..='Z')
        .chain('a'..='z')
        .chain('0'..='9')
        .chain(['+', '/'])
        .collect();
    let mut text = String::new();
    for three in bytes.chunks(3) {
        let at = |place: usize| u32::from(three.get(place).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for place in 0..4_usize {
            let shift = 18 - 6 * u32::try_from(place).unwrap_or(0);
            let index = usize::try_from(bits >> shift & 63).unwrap_or(0);
            let letter = letters.get(index).copied().unwrap_or('=');
            text.push(if place <= three.len() { letter } else { '=' });
        }
    }
    text
}
