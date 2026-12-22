//! The functions of the standard library that bring a value from outside into the program, pass
//! it on, or panic for some values of it (TYP-65). One row is one function.

use asterion_resolve::{ItemKind, Program};
use asterion_span::{FileId, ItemId, Symbol, UnorderedMap};

/// Where a value from outside comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Request,
    Argument,
    Variable,
    File,
    Network,
    Input,
    Answer,
}

/// What can be wrong with a value that reaches an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Danger {
    /// A divisor: it can be 0.
    Zero,
    /// A position: it can be outside the array.
    Position,
    /// A text: it can be empty.
    Empty,
    /// A count of characters: it can make a text that is too long.
    Large,
    /// The low bound of `clamp` or `between`: it can be larger than `high`.
    Low,
    /// The high bound of `clamp` or `between`: it can be smaller than `low`.
    High,
    /// A count of bits: it can be the width of the type or more.
    Width,
}

/// What a function does with values from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Does {
    /// It gives a value from outside.
    Gives(Source),
    /// It gives the value of the parameter at this position in another form.
    Keeps(usize),
    /// It gives a part of the parameter at this position.
    Takes(usize),
    /// It gives a measure of the parameter at this position, such as its length.
    Measures(usize),
    /// It gives the pieces of the text at this position, of which there is one at least.
    Splits(usize),
    /// It panics for some values of the parameter at this position.
    Stops(usize, Danger),
    /// It calls the function at this position with a value from outside.
    Calls(usize, Source),
}

/// One function of the standard library: its modules, its name, and what it does.
struct Row {
    modules: &'static [&'static str],
    name: &'static str,
    does: Does,
}

const fn row(modules: &'static [&'static str], name: &'static str, does: Does) -> Row {
    Row {
        modules,
        name,
        does,
    }
}

const INTEGERS: &[&str] = &[
    "std/i8",
    "std/i16",
    "std/i32",
    "std/i64",
    "std/u8",
    "std/u16",
    "std/u32",
    "std/u64",
    "std/usize",
];
const NUMBERS: &[&str] = &[
    "std/i8",
    "std/i16",
    "std/i32",
    "std/i64",
    "std/u8",
    "std/u16",
    "std/u32",
    "std/u64",
    "std/usize",
    "std/f32",
    "std/f64",
];
const ENV: &[&str] = &["std/env"];
const CONSOLE: &[&str] = &["std/console"];
const FILES: &[&str] = &["std/files"];
const NET: &[&str] = &["std/net"];
const HTTP: &[&str] = &["std/http"];
const ROUTE: &[&str] = &["std/http/route"];
const JSON: &[&str] = &["std/json"];
const REMOTE: &[&str] = &["std/remote"];
const STRING: &[&str] = &["std/string"];
const ARRAY: &[&str] = &["std/array"];
const RANDOM: &[&str] = &["std/random"];
const WRAPPERS: &[&str] = &["std/option", "std/result"];

/// Operations of effects are written as `Effect.operation`.
const ROWS: &[Row] = &[
    row(ENV, "Env.args", Does::Gives(Source::Argument)),
    row(ENV, "Env.var", Does::Gives(Source::Variable)),
    row(CONSOLE, "Console.read_line", Does::Gives(Source::Input)),
    row(CONSOLE, "Console.read_all", Does::Gives(Source::Input)),
    row(FILES, "Files.read", Does::Gives(Source::File)),
    row(FILES, "Files.read_line", Does::Gives(Source::File)),
    row(FILES, "read_bytes", Does::Gives(Source::File)),
    row(FILES, "read_text", Does::Gives(Source::File)),
    row(NET, "Net.read", Does::Gives(Source::Network)),
    row(NET, "read_line", Does::Gives(Source::Network)),
    row(HTTP, "Http.open", Does::Gives(Source::Answer)),
    row(HTTP, "Http.read", Does::Gives(Source::Answer)),
    row(HTTP, "HttpParts.reply", Does::Gives(Source::Answer)),
    row(HTTP, "send", Does::Gives(Source::Answer)),
    row(HTTP, "get", Does::Gives(Source::Answer)),
    row(HTTP, "post", Does::Gives(Source::Answer)),
    row(HTTP, "HttpServer.next", Does::Gives(Source::Request)),
    row(ROUTE, "get", Does::Calls(1, Source::Request)),
    row(ROUTE, "post", Does::Calls(1, Source::Request)),
    row(ROUTE, "put", Does::Calls(1, Source::Request)),
    row(ROUTE, "patch", Does::Calls(1, Source::Request)),
    row(ROUTE, "delete", Does::Calls(1, Source::Request)),
    row(ROUTE, "on", Does::Calls(2, Source::Request)),
    row(ROUTE, "all", Does::Calls(0, Source::Request)),
    row(HTTP, "request_of", Does::Takes(0)),
    row(HTTP, "path", Does::Takes(0)),
    row(HTTP, "query", Does::Takes(0)),
    row(HTTP, "part", Does::Takes(0)),
    row(HTTP, "read_query", Does::Takes(0)),
    row(HTTP, "read_headers", Does::Takes(0)),
    row(HTTP, "read_json", Does::Takes(0)),
    row(HTTP, "read_form", Does::Takes(0)),
    row(HTTP, "cookie", Does::Takes(0)),
    row(HTTP, "decode", Does::Takes(0)),
    row(HTTP, "header", Does::Takes(0)),
    row(HTTP, "header_values", Does::Takes(0)),
    row(HTTP, "decode_segment", Does::Takes(0)),
    row(HTTP, "text", Does::Takes(0)),
    row(HTTP, "status", Does::Takes(0)),
    row(HTTP, "headers", Does::Takes(0)),
    row(JSON, "decode_text", Does::Takes(0)),
    row(JSON, "parse", Does::Takes(0)),
    row(REMOTE, "call_of", Does::Takes(1)),
    row(NUMBERS, "parse", Does::Keeps(0)),
    row(INTEGERS, "to_i16", Does::Keeps(0)),
    row(INTEGERS, "to_i32", Does::Keeps(0)),
    row(INTEGERS, "to_i64", Does::Keeps(0)),
    row(INTEGERS, "to_u16", Does::Keeps(0)),
    row(INTEGERS, "to_u32", Does::Keeps(0)),
    row(INTEGERS, "to_u64", Does::Keeps(0)),
    row(INTEGERS, "to_usize", Does::Keeps(0)),
    row(INTEGERS, "try_to_i8", Does::Keeps(0)),
    row(INTEGERS, "try_to_i16", Does::Keeps(0)),
    row(INTEGERS, "try_to_i32", Does::Keeps(0)),
    row(INTEGERS, "try_to_i64", Does::Keeps(0)),
    row(INTEGERS, "try_to_u8", Does::Keeps(0)),
    row(INTEGERS, "try_to_u16", Does::Keeps(0)),
    row(INTEGERS, "try_to_u32", Does::Keeps(0)),
    row(INTEGERS, "try_to_u64", Does::Keeps(0)),
    row(INTEGERS, "try_to_usize", Does::Keeps(0)),
    row(WRAPPERS, "unwrap_or", Does::Keeps(0)),
    row(WRAPPERS, "unwrap_or", Does::Keeps(1)),
    row(WRAPPERS, "unwrap_or_else", Does::Keeps(0)),
    row(WRAPPERS, "expect", Does::Keeps(0)),
    row(WRAPPERS, "or_fail", Does::Keeps(0)),
    row(WRAPPERS, "ok", Does::Keeps(0)),
    row(WRAPPERS, "ok_or", Does::Keeps(0)),
    row(STRING, "trim", Does::Keeps(0)),
    row(STRING, "trim_start", Does::Keeps(0)),
    row(STRING, "trim_end", Does::Keeps(0)),
    row(STRING, "to_lower", Does::Keeps(0)),
    row(STRING, "to_upper", Does::Keeps(0)),
    row(STRING, "strip_prefix", Does::Keeps(0)),
    row(STRING, "strip_suffix", Does::Keeps(0)),
    row(STRING, "split", Does::Splits(0)),
    row(STRING, "split_once", Does::Takes(0)),
    row(STRING, "lines", Does::Takes(0)),
    row(STRING, "chars", Does::Takes(0)),
    row(STRING, "to_bytes", Does::Takes(0)),
    row(STRING, "from_bytes", Does::Takes(0)),
    row(STRING, "byte_len", Does::Measures(0)),
    row(STRING, "char_count", Does::Measures(0)),
    row(ARRAY, "first", Does::Takes(0)),
    row(ARRAY, "last", Does::Takes(0)),
    row(ARRAY, "get", Does::Takes(0)),
    row(ARRAY, "len", Does::Measures(0)),
    row(ARRAY, "slice", Does::Stops(1, Danger::Position)),
    row(ARRAY, "slice", Does::Stops(2, Danger::Position)),
    row(ARRAY, "set", Does::Stops(1, Danger::Position)),
    row(STRING, "split", Does::Stops(1, Danger::Empty)),
    row(STRING, "split_once", Does::Stops(1, Danger::Empty)),
    row(STRING, "replace", Does::Stops(1, Danger::Empty)),
    row(STRING, "repeat", Does::Stops(1, Danger::Large)),
    row(STRING, "pad_start", Does::Stops(1, Danger::Large)),
    row(STRING, "pad_end", Does::Stops(1, Danger::Large)),
    row(NUMBERS, "clamp", Does::Stops(1, Danger::Low)),
    row(NUMBERS, "clamp", Does::Stops(2, Danger::High)),
    row(RANDOM, "between", Does::Stops(0, Danger::Low)),
    row(RANDOM, "between", Does::Stops(1, Danger::High)),
    row(RANDOM, "text", Does::Stops(1, Danger::Empty)),
    row(INTEGERS, "shift_left", Does::Stops(1, Danger::Width)),
    row(INTEGERS, "shift_right", Does::Stops(1, Danger::Width)),
];

/// A function of the standard library, or an operation of an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Function(FileId, Symbol),
    Operation(ItemId, Symbol),
}

/// The rows, found by the declaration that they are about.
pub(crate) struct Table {
    rows: UnorderedMap<Key, Vec<Does>>,
}

impl Table {
    /// Finds the declarations of the rows in the modules of the standard library that the program
    /// has. A row whose module or name is not there is left out.
    pub(crate) fn new(program: Program<'_>) -> Self {
        let mut rows: UnorderedMap<Key, Vec<Does>> = UnorderedMap::default();
        for row in ROWS {
            for module in row.modules {
                let Some(file) = program.modules.find(module) else {
                    continue;
                };
                if let Some(key) = key(program, file, row.name) {
                    rows.or_default(key).push(row.does);
                }
            }
        }
        Self { rows }
    }

    /// What the function or operation does, in the order of the rows.
    pub(crate) fn find(&self, key: Key) -> &[Does] {
        self.rows.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// The key of `name` in `file`, where `Effect.operation` names an operation.
fn key(program: Program<'_>, file: FileId, name: &str) -> Option<Key> {
    let symbols = program.symbols;
    let Some((effect, operation)) = name.split_once('.') else {
        let function = program.given(file, symbols.find(name)?)?.item.id;
        return Some(Key::Function(function.file, function.name));
    };
    let effect = program.given(file, symbols.find(effect)?)?.item;
    if !matches!(effect.kind, ItemKind::Effect(_)) {
        return None;
    }
    Some(Key::Operation(effect.id, symbols.find(operation)?))
}
