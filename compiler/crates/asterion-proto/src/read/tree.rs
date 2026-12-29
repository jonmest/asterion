//! What is in a `.proto` file.

/// A `.proto` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    /// Its path, as an import names it.
    pub(crate) path: String,
    pub(crate) syntax: Syntax,
    pub(crate) package: String,
    pub(crate) imports: Vec<Import>,
    pub(crate) messages: Vec<Message>,
    pub(crate) enums: Vec<Enum>,
    pub(crate) extensions: Vec<Extension>,
    pub(crate) services: Vec<Service>,
    pub(crate) features: Features,
}

/// Which rules a file follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Syntax {
    Proto2,
    Proto3,
    /// An edition, by its year.
    Edition(u32),
}

/// A file that another one uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Import {
    pub(crate) path: String,
    pub(crate) line: u32,
    /// Whether who imports the file sees this one as well.
    pub(crate) is_public: bool,
}

/// What an edition lets a file, a message, or a field choose.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Features {
    pub(crate) presence: Option<Presence>,
    pub(crate) is_packed: Option<bool>,
    /// Whether a message is written in the form of a group.
    pub(crate) is_delimited: Option<bool>,
}

impl Features {
    /// These, and those of what is around for what they do not say.
    pub(crate) fn or(self, outer: Features) -> Features {
        Features {
            presence: self.presence.or(outer.presence),
            is_packed: self.is_packed.or(outer.is_packed),
            is_delimited: self.is_delimited.or(outer.is_delimited),
        }
    }
}

/// Whether a field says that it is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Presence {
    Explicit,
    Implicit,
    Required,
}

/// A message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Message {
    pub(crate) name: String,
    pub(crate) line: u32,
    pub(crate) comment: Vec<String>,
    pub(crate) fields: Vec<Field>,
    pub(crate) choices: Vec<Choice>,
    pub(crate) messages: Vec<Message>,
    pub(crate) enums: Vec<Enum>,
    pub(crate) extensions: Vec<Extension>,
    /// Whether it is the entry of a map, which the file does not write.
    pub(crate) is_entry: bool,
}

/// A field that a file adds to a message, often to one of another file. Programs have it among the
/// fields that they do not know, and only the description of the file names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Extension {
    /// The name of the message, whole once names are looked up.
    pub(crate) of: String,
    pub(crate) field: Field,
}

/// A `oneof`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub(crate) name: String,
    pub(crate) comment: Vec<String>,
}

/// A field of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) line: u32,
    pub(crate) comment: Vec<String>,
    pub(crate) number: u32,
    pub(crate) label: Label,
    pub(crate) kind: Kind,
    /// The place of its `oneof` in the message.
    pub(crate) choice: Option<usize>,
    pub(crate) options: Options,
}

/// The options of a field that mean something here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) is_deprecated: bool,
    pub(crate) json_name: Option<String>,
    /// What a field of `proto2` is without being there, as text.
    pub(crate) default: Option<String>,
    pub(crate) features: Features,
}

/// What stands before the type of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Label {
    None,
    Optional,
    Required,
    Repeated,
}

/// The type of a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Plain(Plain),
    /// A name as the file writes it. Only before names are looked up.
    Written(String),
    /// The whole name of a message.
    Message(String),
    /// The whole name of an `enum`.
    Enum(String),
    /// The whole name of a message in the form of a group.
    Group(String),
}

/// A type that `.proto` files have themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Plain {
    Double,
    Float,
    Int64,
    Uint64,
    Int32,
    Fixed64,
    Fixed32,
    Bool,
    String,
    Bytes,
    Uint32,
    Sfixed32,
    Sfixed64,
    Sint32,
    Sint64,
}

impl Plain {
    const ALL: [Plain; 15] = [
        Plain::Double,
        Plain::Float,
        Plain::Int64,
        Plain::Uint64,
        Plain::Int32,
        Plain::Fixed64,
        Plain::Fixed32,
        Plain::Bool,
        Plain::String,
        Plain::Bytes,
        Plain::Uint32,
        Plain::Sfixed32,
        Plain::Sfixed64,
        Plain::Sint32,
        Plain::Sint64,
    ];

    /// The type with this name in a `.proto` file.
    pub(crate) fn named(name: &str) -> Option<Plain> {
        Plain::ALL.into_iter().find(|plain| plain.name() == name)
    }

    /// Its name in a `.proto` file, which its kind in `std/encoding/proto/coding` has as well.
    pub(crate) fn name(self) -> &'static str {
        self.facts().0
    }

    /// Its type in the program.
    pub(crate) fn type_name(self) -> &'static str {
        self.facts().1
    }

    /// Its number in a description.
    pub(crate) fn number(self) -> u64 {
        self.facts().2
    }

    fn facts(self) -> (&'static str, &'static str, u64) {
        match self {
            Plain::Double => ("double", "f64", 1),
            Plain::Float => ("float", "f32", 2),
            Plain::Int64 => ("int64", "i64", 3),
            Plain::Uint64 => ("uint64", "u64", 4),
            Plain::Int32 => ("int32", "i32", 5),
            Plain::Fixed64 => ("fixed64", "u64", 6),
            Plain::Fixed32 => ("fixed32", "u32", 7),
            Plain::Bool => ("bool", "Bool", 8),
            Plain::String => ("string", "String", 9),
            Plain::Bytes => ("bytes", "Array[u8]", 12),
            Plain::Uint32 => ("uint32", "u32", 13),
            Plain::Sfixed32 => ("sfixed32", "i32", 15),
            Plain::Sfixed64 => ("sfixed64", "i64", 16),
            Plain::Sint32 => ("sint32", "i32", 17),
            Plain::Sint64 => ("sint64", "i64", 18),
        }
    }

    /// Whether several values of the type can be together in one field.
    pub(crate) fn can_be_packed(self) -> bool {
        !matches!(self, Plain::String | Plain::Bytes)
    }

    /// Whether the type can be the key of a map.
    pub(crate) fn can_be_key(self) -> bool {
        !matches!(self, Plain::Double | Plain::Float | Plain::Bytes)
    }
}

/// An `enum`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Enum {
    pub(crate) name: String,
    pub(crate) line: u32,
    pub(crate) comment: Vec<String>,
    pub(crate) values: Vec<EnumValue>,
    pub(crate) has_aliases: bool,
}

/// A name for a number of an `enum`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnumValue {
    pub(crate) name: String,
    pub(crate) number: i32,
    pub(crate) comment: Vec<String>,
}

/// A service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Service {
    pub(crate) name: String,
    pub(crate) line: u32,
    pub(crate) comment: Vec<String>,
    pub(crate) methods: Vec<Method>,
}

/// What one can ask of a service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Method {
    pub(crate) name: String,
    pub(crate) line: u32,
    pub(crate) comment: Vec<String>,
    pub(crate) request: Side,
    pub(crate) answer: Side,
    pub(crate) is_deprecated: bool,
}

/// What one side of a call sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Side {
    /// The name of a message, whole once names are looked up.
    pub(crate) message: String,
    pub(crate) is_stream: bool,
}
