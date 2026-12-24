//! The types of the database, and which of them have a form that this client reads.

use std::sync::Arc;

/// A type of the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Type {
    /// The name, such as `int4`, or `int4[]` for an array.
    pub(crate) name: String,
    pub(crate) form: Form,
}

/// What a value of a type looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Form {
    Flag,
    Int2,
    Int4,
    Int8,
    Oid,
    Float4,
    Float8,
    Numeric,
    /// Text of any length, and `void`, which is empty.
    Text,
    Moment,
    Day,
    Hours,
    Shown,
    /// An `interval`, which is read as text and takes a length of time.
    Length,
    Id,
    Json,
    Jsonb,
    Bytes,
    /// The names of an enum.
    Enum,
    Array(Arc<Type>),
    /// A type with a rule.
    Domain(Arc<Type>),
    /// A type that Asterion has none for. Its values come and go as text.
    Other,
}

impl Type {
    /// An array of this type.
    pub(crate) fn array(self: &Arc<Type>) -> Type {
        Type {
            name: format!("{}[]", self.name),
            form: Form::Array(Arc::clone(self)),
        }
    }

    /// A type of which nothing is known but its name.
    pub(crate) fn other(name: String) -> Type {
        Type {
            name,
            form: Form::Other,
        }
    }

    /// Whether this client reads the binary form of its values.
    pub(crate) fn is_read(&self) -> bool {
        match &self.form {
            Form::Array(inside) | Form::Domain(inside) => inside.is_read(),
            Form::Other => false,
            Form::Flag
            | Form::Int2
            | Form::Int4
            | Form::Int8
            | Form::Oid
            | Form::Float4
            | Form::Float8
            | Form::Numeric
            | Form::Text
            | Form::Moment
            | Form::Day
            | Form::Hours
            | Form::Shown
            | Form::Length
            | Form::Id
            | Form::Json
            | Form::Jsonb
            | Form::Bytes
            | Form::Enum => true,
        }
    }

    /// The type that a domain has a rule for, or the type itself.
    pub(crate) fn inside(&self) -> &Type {
        match &self.form {
            Form::Domain(inside) => inside.inside(),
            Form::Flag
            | Form::Int2
            | Form::Int4
            | Form::Int8
            | Form::Oid
            | Form::Float4
            | Form::Float8
            | Form::Numeric
            | Form::Text
            | Form::Moment
            | Form::Day
            | Form::Hours
            | Form::Shown
            | Form::Length
            | Form::Id
            | Form::Json
            | Form::Jsonb
            | Form::Bytes
            | Form::Enum
            | Form::Array(_)
            | Form::Other => self,
        }
    }
}

/// A type that every database has under the same number.
struct BuiltIn {
    number: u32,
    /// The number of an array of it, or 0.
    array: u32,
    name: &'static str,
    form: Form,
}

/// The types with a number that never changes. The others are asked from the server.
const BUILT_IN: [BuiltIn; 25] = [
    built(16, 1000, "bool", Form::Flag),
    built(17, 1001, "bytea", Form::Bytes),
    built(18, 1002, "char", Form::Text),
    built(19, 1003, "name", Form::Text),
    built(20, 1016, "int8", Form::Int8),
    built(21, 1005, "int2", Form::Int2),
    built(23, 1007, "int4", Form::Int4),
    built(25, 1009, "text", Form::Text),
    built(26, 1028, "oid", Form::Oid),
    built(114, 199, "json", Form::Json),
    built(700, 1021, "float4", Form::Float4),
    built(701, 1022, "float8", Form::Float8),
    built(705, 0, "unknown", Form::Text),
    built(1042, 1014, "bpchar", Form::Text),
    built(1043, 1015, "varchar", Form::Text),
    built(1082, 1182, "date", Form::Day),
    built(1083, 1183, "time", Form::Hours),
    built(1114, 1115, "timestamp", Form::Shown),
    built(1184, 1185, "timestamptz", Form::Moment),
    built(1186, 1187, "interval", Form::Length),
    built(1700, 1231, "numeric", Form::Numeric),
    built(2205, 2210, "regclass", Form::Other),
    built(2278, 0, "void", Form::Text),
    built(2950, 2951, "uuid", Form::Id),
    built(3802, 3807, "jsonb", Form::Jsonb),
];

const fn built(number: u32, array: u32, name: &'static str, form: Form) -> BuiltIn {
    BuiltIn {
        number,
        array,
        name,
        form,
    }
}

/// A type and its number.
pub(crate) struct Numbered {
    pub(crate) number: u32,
    pub(crate) ty: Arc<Type>,
}

/// The types that every database has, with their arrays.
pub(crate) fn built_in() -> Vec<Numbered> {
    let mut all = Vec::with_capacity(2 * BUILT_IN.len());
    for BuiltIn {
        number,
        array,
        name,
        form,
    } in BUILT_IN
    {
        let ty = Arc::new(Type {
            name: name.to_owned(),
            form,
        });
        if array != 0 {
            all.push(Numbered {
                number: array,
                ty: Arc::new(ty.array()),
            });
        }
        all.push(Numbered { number, ty });
    }
    all
}
