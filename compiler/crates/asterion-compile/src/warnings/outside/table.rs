//! The functions of the standard library that bring a value from outside into the program, pass
//! it on, or panic for some values of it (TYP-65). One row is one function.

use asterion_resolve::{ItemKind, Program};
use asterion_span::{FileId, ItemId, Symbol, UnorderedMap};
use asterion_spec::library::paths;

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
    /// A position that can also be the one behind the last element.
    End,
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
    /// A number: another type may not have it.
    Fit,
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
    /// The same, and no other function gives `None` there: the program looks at the value first.
    Refuses(usize, Danger),
    /// It calls the function at this position with a value from outside.
    Calls(usize, Source),
    /// It gives the smaller one of its first two parameters.
    Least,
    /// It gives the larger one of its first two parameters.
    Most,
    /// It gives the first parameter, or the nearest one between the other two.
    Clamps,
    /// It says whether the length of its parameter is 0.
    IsEmpty,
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

const NUMERIC: &[&str] = &[paths::NUMERIC];
const INTEGER: &[&str] = &[paths::INTEGER];
const FLOAT: &[&str] = &[paths::FLOAT];
const COMPARE: &[&str] = &[paths::COMPARE];
const ENV: &[&str] = &[paths::ENV];
const CONSOLE: &[&str] = &[paths::CONSOLE];
const FILES: &[&str] = &[paths::FILES, paths::FILES_WHOLE];
const OPEN_FILE: &[&str] = &[paths::FILES_FILE];
const TCP: &[&str] = &[paths::TCP];
const HTTP: &[&str] = &[paths::HTTP];
const REQUEST: &[&str] = &[paths::HTTP_REQUEST];
const RESPONSE: &[&str] = &[paths::HTTP_RESPONSE];
const SENDING: &[&str] = &[paths::HTTP_SENDING];
const CLIENT: &[&str] = &[paths::HTTP_CLIENT];
const ROUTE: &[&str] = &[paths::HTTP_ROUTE];
const NET_PATH: &[&str] = &[paths::NET_PATH];
const ADDRESSES: &[&str] = &[paths::HTTP_ADDRESSES];
const URLS: &[&str] = &[paths::URLS];
const JSON: &[&str] = &[paths::JSON_READ];
const REMOTE_IN: &[&str] = &[paths::REMOTE_INCOMING];
const REMOTE_OUT: &[&str] = &[paths::REMOTE_SERVICE];
const STRING: &[&str] = &[paths::STRING];
const ARRAY: &[&str] = &[paths::ARRAY];
const RANDOM: &[&str] = &[paths::RANDOM];
const WRAPPERS: &[&str] = &[paths::OPTION, paths::RESULT];

/// Operations of effects are written as `Effect.operation`, and functions of traits as
/// `Trait.function`.
const ROWS: &[Row] = &[
    row(ENV, "Env.arguments", Does::Gives(Source::Argument)),
    row(ENV, "Env.variable", Does::Gives(Source::Variable)),
    row(CONSOLE, "Console.read_line", Does::Gives(Source::Input)),
    row(CONSOLE, "Console.read_bytes", Does::Gives(Source::Input)),
    row(CONSOLE, "read_all", Does::Gives(Source::Input)),
    row(CONSOLE, "ask", Does::Gives(Source::Input)),
    row(OPEN_FILE, "read", Does::Gives(Source::File)),
    row(OPEN_FILE, "read_line", Does::Gives(Source::File)),
    row(FILES, "read_bytes", Does::Gives(Source::File)),
    row(FILES, "read_text", Does::Gives(Source::File)),
    row(TCP, "Tcp.read_some", Does::Gives(Source::Network)),
    row(TCP, "read", Does::Gives(Source::Network)),
    row(TCP, "read_line", Does::Gives(Source::Network)),
    row(HTTP, "Http.download", Does::Gives(Source::Answer)),
    row(SENDING, "get", Does::Gives(Source::Answer)),
    row(SENDING, "post", Does::Gives(Source::Answer)),
    row(SENDING, "send", Does::Gives(Source::Answer)),
    row(CLIENT, "get", Does::Gives(Source::Answer)),
    row(CLIENT, "post", Does::Gives(Source::Answer)),
    row(CLIENT, "put", Does::Gives(Source::Answer)),
    row(CLIENT, "patch", Does::Gives(Source::Answer)),
    row(CLIENT, "delete", Does::Gives(Source::Answer)),
    row(CLIENT, "send", Does::Gives(Source::Answer)),
    row(CLIENT, "send_stream", Does::Gives(Source::Answer)),
    row(CLIENT, "open", Does::Gives(Source::Answer)),
    row(
        HTTP,
        "HttpServer.next_request",
        Does::Gives(Source::Request),
    ),
    row(HTTP, "serve", Does::Calls(1, Source::Request)),
    row(HTTP, "answer", Does::Calls(0, Source::Request)),
    row(HTTP, "answered", Does::Calls(0, Source::Request)),
    row(ROUTE, "get", Does::Calls(1, Source::Request)),
    row(ROUTE, "post", Does::Calls(1, Source::Request)),
    row(ROUTE, "put", Does::Calls(1, Source::Request)),
    row(ROUTE, "patch", Does::Calls(1, Source::Request)),
    row(ROUTE, "delete", Does::Calls(1, Source::Request)),
    row(ROUTE, "on", Does::Calls(2, Source::Request)),
    row(ROUTE, "all", Does::Calls(0, Source::Request)),
    row(REQUEST, "path", Does::Takes(0)),
    row(REQUEST, "raw_path", Does::Takes(0)),
    row(NET_PATH, "steps", Does::Takes(0)),
    row(ADDRESSES, "part", Does::Takes(0)),
    row(REQUEST, "query", Does::Takes(0)),
    row(REQUEST, "param", Does::Takes(0)),
    row(REQUEST, "read_query", Does::Takes(0)),
    row(REQUEST, "read_json", Does::Takes(0)),
    row(REQUEST, "read_form", Does::Takes(0)),
    row(REQUEST, "read_text", Does::Takes(0)),
    row(REQUEST, "cookie", Does::Takes(0)),
    row(REQUEST, "header", Does::Takes(0)),
    row(REQUEST, "header_values", Does::Takes(0)),
    row(REQUEST, "bearer_token", Does::Takes(0)),
    row(REQUEST, "body_stream", Does::Takes(0)),
    row(RESPONSE, "read_json", Does::Takes(0)),
    row(RESPONSE, "read_text", Does::Takes(0)),
    row(RESPONSE, "header", Does::Takes(0)),
    row(RESPONSE, "header_values", Does::Takes(0)),
    row(URLS, "decode", Does::Takes(0)),
    row(URLS, "decode_query", Does::Takes(0)),
    row(JSON, "decode", Does::Takes(0)),
    row(JSON, "parse", Does::Takes(0)),
    row(REMOTE_IN, "argument", Does::Gives(Source::Request)),
    row(REMOTE_OUT, "send", Does::Gives(Source::Answer)),
    row(REMOTE_OUT, "send_result", Does::Gives(Source::Answer)),
    row(REMOTE_OUT, "send_feed", Does::Gives(Source::Answer)),
    row(INTEGER, "Integer.parse", Does::Keeps(0)),
    row(INTEGER, "Integer.parse_base", Does::Keeps(0)),
    row(FLOAT, "Float.parse", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i8", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i8", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_i8", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i16", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i16", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_i16", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i32", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i32", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_i32", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i64", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_i64", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_i64", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u8", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u8", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_u8", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u16", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u16", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_u16", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u32", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u32", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_u32", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u64", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_u64", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_u64", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_usize", Does::Keeps(0)),
    row(NUMERIC, "Numeric.to_usize", Does::Stops(0, Danger::Fit)),
    row(NUMERIC, "Numeric.try_to_usize", Does::Keeps(0)),
    row(WRAPPERS, "unwrap_or", Does::Keeps(0)),
    row(WRAPPERS, "unwrap_or", Does::Keeps(1)),
    row(WRAPPERS, "unwrap_or_else", Does::Keeps(0)),
    row(WRAPPERS, "expect", Does::Keeps(0)),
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
    row(STRING, "split_last", Does::Takes(0)),
    row(STRING, "lines", Does::Takes(0)),
    row(STRING, "chars", Does::Takes(0)),
    row(STRING, "to_bytes", Does::Takes(0)),
    row(STRING, "from_bytes", Does::Takes(0)),
    row(STRING, "byte_len", Does::Measures(0)),
    row(STRING, "char_len", Does::Measures(0)),
    row(ARRAY, "first", Does::Takes(0)),
    row(ARRAY, "last", Does::Takes(0)),
    row(ARRAY, "get", Does::Takes(0)),
    row(ARRAY, "len", Does::Measures(0)),
    row(ARRAY, "slice", Does::Refuses(1, Danger::End)),
    row(ARRAY, "slice", Does::Refuses(2, Danger::End)),
    row(ARRAY, "set", Does::Refuses(1, Danger::Position)),
    row(ARRAY, "insert", Does::Refuses(1, Danger::End)),
    row(ARRAY, "remove", Does::Refuses(1, Danger::Position)),
    row(STRING, "split_last", Does::Refuses(1, Danger::Empty)),
    row(STRING, "split", Does::Refuses(1, Danger::Empty)),
    row(STRING, "split_once", Does::Refuses(1, Danger::Empty)),
    row(STRING, "replace", Does::Refuses(1, Danger::Empty)),
    row(STRING, "repeat", Does::Refuses(1, Danger::Large)),
    row(STRING, "pad_start", Does::Refuses(1, Danger::Large)),
    row(STRING, "pad_end", Does::Refuses(1, Danger::Large)),
    row(ARRAY, "is_empty", Does::IsEmpty),
    row(STRING, "is_empty", Does::IsEmpty),
    row(COMPARE, "Ord.min", Does::Least),
    row(COMPARE, "Ord.max", Does::Most),
    row(COMPARE, "Ord.clamp", Does::Clamps),
    row(COMPARE, "Ord.clamp", Does::Stops(1, Danger::Low)),
    row(COMPARE, "Ord.clamp", Does::Stops(2, Danger::High)),
    row(RANDOM, "between", Does::Refuses(0, Danger::Low)),
    row(RANDOM, "between", Does::Refuses(1, Danger::High)),
    row(RANDOM, "text", Does::Refuses(1, Danger::Empty)),
    row(INTEGER, "Integer.shift_left", Does::Stops(1, Danger::Width)),
    row(
        INTEGER,
        "Integer.shift_right",
        Does::Stops(1, Danger::Width),
    ),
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
    /// The functions of each module that give a length.
    lengths: UnorderedMap<FileId, Vec<ItemId>>,
}

impl Table {
    /// Finds the declarations of the rows in the modules of the standard library that the program
    /// has. A row whose module or name is not there is left out.
    pub(crate) fn new(program: Program<'_>) -> Self {
        let mut rows: UnorderedMap<Key, Vec<Does>> = UnorderedMap::default();
        let mut lengths: UnorderedMap<FileId, Vec<ItemId>> = UnorderedMap::default();
        for row in ROWS {
            for module in row.modules {
                let Some(file) = program.modules.find(module) else {
                    continue;
                };
                if let Some(key) = key(program, file, row.name) {
                    rows.or_default(key).push(row.does);
                }
                if let Does::Measures(_) = row.does
                    && let Some(name) = program.symbols.find(row.name)
                    && let Some(given) = program.given(file, name)
                {
                    lengths.or_default(given.item.id.file).push(given.item.id);
                }
            }
        }
        Self { rows, lengths }
    }

    /// The functions that give a length, in the module of this one.
    pub(crate) fn lengths_beside(&self, item: ItemId) -> &[ItemId] {
        self.lengths.get(&item.file).map_or(&[], Vec::as_slice)
    }

    /// What the function or operation does, in the order of the rows.
    pub(crate) fn find(&self, key: Key) -> &[Does] {
        self.rows.get(&key).map_or(&[], Vec::as_slice)
    }
}

/// The key of `name` in `file`, where `Effect.operation` names an operation, and `Trait.function` a
/// function of a trait.
fn key(program: Program<'_>, file: FileId, name: &str) -> Option<Key> {
    let symbols = program.symbols;
    let Some((effect, operation)) = name.split_once('.') else {
        let function = program.given(file, symbols.find(name)?)?.item.id;
        return Some(Key::Function(function.file, function.name));
    };
    let effect = program.given(file, symbols.find(effect)?)?.item;
    if effect.kind == ItemKind::Trait {
        let function = (program.trees)(effect.id.file).named(symbols.find(name)?)?;
        return Some(Key::Function(function.id.file, function.id.name));
    }
    if !matches!(effect.kind, ItemKind::Effect(_)) {
        return None;
    }
    Some(Key::Operation(effect.id, symbols.find(operation)?))
}

#[cfg(test)]
mod tests {
    use super::{ROWS, Row};
    use crate::Library;

    // [TYP-65]
    #[test]
    fn each_function_in_the_table_is_in_the_library() {
        let library = Library::new();
        let is_there = |row: &&Row| {
            row.modules
                .iter()
                .any(|module| library.has(module, row.name))
        };
        let missing = ROWS.iter().filter(|row| !is_there(row));
        let missing: Vec<_> = missing.map(|row| (row.modules, row.name)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}
