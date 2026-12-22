//! The files of the standard library, which are inside the compiler.

use std::collections::{BTreeMap, BTreeSet};

const PRELUDE: &str = include_str!("../../../../../stdlib/src/prelude.ast");

/// The other modules of the standard library.
const LIBRARY: &[(&str, &str)] = &[
    (
        "std/args",
        include_str!("../../../../../stdlib/src/args.ast"),
    ),
    (
        "std/packed",
        include_str!("../../../../../stdlib/src/packed.ast"),
    ),
    (
        "std/path",
        include_str!("../../../../../stdlib/src/path.ast"),
    ),
    (
        "std/option",
        include_str!("../../../../../stdlib/src/option.ast"),
    ),
    (
        "std/result",
        include_str!("../../../../../stdlib/src/result.ast"),
    ),
    (
        "std/list",
        include_str!("../../../../../stdlib/src/list.ast"),
    ),
    ("std/map", include_str!("../../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../../stdlib/src/set.ast")),
    (
        "std/decimal",
        include_str!("../../../../../stdlib/src/decimal.ast"),
    ),
    (
        "std/array",
        include_str!("../../../../../stdlib/src/array.ast"),
    ),
    (
        "std/async",
        include_str!("../../../../../stdlib/src/async.ast"),
    ),
    ("std/aws", include_str!("../../../../../stdlib/src/aws.ast")),
    (
        "std/clock",
        include_str!("../../../../../stdlib/src/clock.ast"),
    ),
    (
        "std/compress",
        include_str!("../../../../../stdlib/src/compress.ast"),
    ),
    (
        "std/compress/zip",
        include_str!("../../../../../stdlib/src/compress/zip.ast"),
    ),
    (
        "std/console",
        include_str!("../../../../../stdlib/src/console.ast"),
    ),
    ("std/csv", include_str!("../../../../../stdlib/src/csv.ast")),
    (
        "std/crypto",
        include_str!("../../../../../stdlib/src/crypto.ast"),
    ),
    (
        "std/crypto/aead",
        include_str!("../../../../../stdlib/src/crypto/aead.ast"),
    ),
    (
        "std/crypto/agreement",
        include_str!("../../../../../stdlib/src/crypto/agreement.ast"),
    ),
    (
        "std/crypto/digest",
        include_str!("../../../../../stdlib/src/crypto/digest.ast"),
    ),
    (
        "std/crypto/keys",
        include_str!("../../../../../stdlib/src/crypto/keys.ast"),
    ),
    (
        "std/crypto/signature",
        include_str!("../../../../../stdlib/src/crypto/signature.ast"),
    ),
    (
        "std/crypto/token",
        include_str!("../../../../../stdlib/src/crypto/token.ast"),
    ),
    (
        "std/database",
        include_str!("../../../../../stdlib/src/database.ast"),
    ),
    (
        "std/database/types",
        include_str!("../../../../../stdlib/src/database/types.ast"),
    ),
    (
        "std/dynamo",
        include_str!("../../../../../stdlib/src/dynamo.ast"),
    ),
    ("std/env", include_str!("../../../../../stdlib/src/env.ast")),
    (
        "std/files",
        include_str!("../../../../../stdlib/src/files.ast"),
    ),
    (
        "std/foreign",
        include_str!("../../../../../stdlib/src/foreign.ast"),
    ),
    (
        "std/http",
        include_str!("../../../../../stdlib/src/http.ast"),
    ),
    (
        "std/inspect",
        include_str!("../../../../../stdlib/src/inspect.ast"),
    ),
    (
        "std/http/around",
        include_str!("../../../../../stdlib/src/http/around.ast"),
    ),
    (
        "std/http/client",
        include_str!("../../../../../stdlib/src/http/client.ast"),
    ),
    (
        "std/http/events",
        include_str!("../../../../../stdlib/src/http/events.ast"),
    ),
    (
        "std/http/fields",
        include_str!("../../../../../stdlib/src/http/fields.ast"),
    ),
    (
        "std/http/form",
        include_str!("../../../../../stdlib/src/http/form.ast"),
    ),
    (
        "std/http/route",
        include_str!("../../../../../stdlib/src/http/route.ast"),
    ),
    (
        "std/http/socket",
        include_str!("../../../../../stdlib/src/http/socket.ast"),
    ),
    (
        "std/http/url",
        include_str!("../../../../../stdlib/src/http/url.ast"),
    ),
    ("std/log", include_str!("../../../../../stdlib/src/log.ast")),
    (
        "std/metrics",
        include_str!("../../../../../stdlib/src/metrics.ast"),
    ),
    ("std/net", include_str!("../../../../../stdlib/src/net.ast")),
    (
        "std/objects",
        include_str!("../../../../../stdlib/src/objects.ast"),
    ),
    (
        "std/objects/folder",
        include_str!("../../../../../stdlib/src/objects/folder.ast"),
    ),
    (
        "std/objects/links",
        include_str!("../../../../../stdlib/src/objects/links.ast"),
    ),
    (
        "std/objects/memory",
        include_str!("../../../../../stdlib/src/objects/memory.ast"),
    ),
    (
        "std/objects/requests",
        include_str!("../../../../../stdlib/src/objects/requests.ast"),
    ),
    (
        "std/objects/server",
        include_str!("../../../../../stdlib/src/objects/server.ast"),
    ),
    (
        "std/postgres",
        include_str!("../../../../../stdlib/src/postgres.ast"),
    ),
    (
        "std/sqlite",
        include_str!("../../../../../stdlib/src/sqlite.ast"),
    ),
    (
        "std/redis",
        include_str!("../../../../../stdlib/src/redis.ast"),
    ),
    (
        "std/redis/hashes",
        include_str!("../../../../../stdlib/src/redis/hashes.ast"),
    ),
    (
        "std/redis/lists",
        include_str!("../../../../../stdlib/src/redis/lists.ast"),
    ),
    (
        "std/redis/locks",
        include_str!("../../../../../stdlib/src/redis/locks.ast"),
    ),
    (
        "std/redis/memory",
        include_str!("../../../../../stdlib/src/redis/memory.ast"),
    ),
    (
        "std/redis/scores",
        include_str!("../../../../../stdlib/src/redis/scores.ast"),
    ),
    (
        "std/redis/sessions",
        include_str!("../../../../../stdlib/src/redis/sessions.ast"),
    ),
    (
        "std/redis/sets",
        include_str!("../../../../../stdlib/src/redis/sets.ast"),
    ),
    (
        "std/redis/stock",
        include_str!("../../../../../stdlib/src/redis/stock.ast"),
    ),
    (
        "std/redis/stock_streams",
        include_str!("../../../../../stdlib/src/redis/stock_streams.ast"),
    ),
    (
        "std/redis/streams",
        include_str!("../../../../../stdlib/src/redis/streams.ast"),
    ),
    (
        "std/redis/values",
        include_str!("../../../../../stdlib/src/redis/values.ast"),
    ),
    (
        "std/redis/wire",
        include_str!("../../../../../stdlib/src/redis/wire.ast"),
    ),
    (
        "std/process",
        include_str!("../../../../../stdlib/src/process.ast"),
    ),
    (
        "std/property",
        include_str!("../../../../../stdlib/src/property.ast"),
    ),
    (
        "std/remote",
        include_str!("../../../../../stdlib/src/remote.ast"),
    ),
    (
        "std/crypto/password",
        include_str!("../../../../../stdlib/src/crypto/password.ast"),
    ),
    (
        "std/random",
        include_str!("../../../../../stdlib/src/random.ast"),
    ),
    (
        "std/regex",
        include_str!("../../../../../stdlib/src/regex.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../../stdlib/src/string.ast"),
    ),
    (
        "std/trace",
        include_str!("../../../../../stdlib/src/trace.ast"),
    ),
    (
        "std/kafka",
        include_str!("../../../../../stdlib/src/kafka.ast"),
    ),
    (
        "std/uuid",
        include_str!("../../../../../stdlib/src/uuid.ast"),
    ),
    (
        "std/testing",
        include_str!("../../../../../stdlib/src/testing.ast"),
    ),
    (
        "std/number",
        include_str!("../../../../../stdlib/src/number.ast"),
    ),
    ("std/i8", include_str!("../../../../../stdlib/src/i8.ast")),
    ("std/i16", include_str!("../../../../../stdlib/src/i16.ast")),
    (
        "std/char",
        include_str!("../../../../../stdlib/src/char.ast"),
    ),
    (
        "std/json",
        include_str!("../../../../../stdlib/src/json.ast"),
    ),
    ("std/i32", include_str!("../../../../../stdlib/src/i32.ast")),
    ("std/i64", include_str!("../../../../../stdlib/src/i64.ast")),
    ("std/u8", include_str!("../../../../../stdlib/src/u8.ast")),
    ("std/u16", include_str!("../../../../../stdlib/src/u16.ast")),
    ("std/u32", include_str!("../../../../../stdlib/src/u32.ast")),
    ("std/u64", include_str!("../../../../../stdlib/src/u64.ast")),
    (
        "std/usize",
        include_str!("../../../../../stdlib/src/usize.ast"),
    ),
    ("std/f32", include_str!("../../../../../stdlib/src/f32.ast")),
    ("std/f64", include_str!("../../../../../stdlib/src/f64.ast")),
    (
        "std/csv_files",
        include_str!("../../../../../stdlib/src/csv_files.ast"),
    ),
    (
        "std/crypto/encoding",
        include_str!("../../../../../stdlib/src/crypto/encoding.ast"),
    ),
    (
        "std/date",
        include_str!("../../../../../stdlib/src/date.ast"),
    ),
    (
        "std/format",
        include_str!("../../../../../stdlib/src/format.ast"),
    ),
    (
        "std/zone",
        include_str!("../../../../../stdlib/src/zone.ast"),
    ),
    (
        "std/crypto/key_set",
        include_str!("../../../../../stdlib/src/crypto/key_set.ast"),
    ),
    (
        "std/oauth",
        include_str!("../../../../../stdlib/src/oauth.ast"),
    ),
    (
        "std/oauth/api",
        include_str!("../../../../../stdlib/src/oauth/api.ast"),
    ),
    (
        "std/oauth/access",
        include_str!("../../../../../stdlib/src/oauth/access.ast"),
    ),
    (
        "std/oauth/pretend",
        include_str!("../../../../../stdlib/src/oauth/pretend.ast"),
    ),
    (
        "std/oauth/providers",
        include_str!("../../../../../stdlib/src/oauth/providers.ast"),
    ),
    (
        "std/oauth/shared",
        include_str!("../../../../../stdlib/src/oauth/shared.ast"),
    ),
    (
        "std/oauth/sign_in",
        include_str!("../../../../../stdlib/src/oauth/sign_in.ast"),
    ),
    (
        "std/session",
        include_str!("../../../../../stdlib/src/session.ast"),
    ),
    (
        "std/cache",
        include_str!("../../../../../stdlib/src/cache.ast"),
    ),
    (
        "std/resilience",
        include_str!("../../../../../stdlib/src/resilience.ast"),
    ),
    (
        "std/settings",
        include_str!("../../../../../stdlib/src/settings.ast"),
    ),
    (
        "std/toml",
        include_str!("../../../../../stdlib/src/toml.ast"),
    ),
    (
        "std/yaml",
        include_str!("../../../../../stdlib/src/yaml.ast"),
    ),
];

/// The standard library that the compiler brings: the path and the text of each module, in a
/// fixed order. The prelude is the first one.
pub fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("prelude", PRELUDE)]
        .into_iter()
        .chain(LIBRARY.iter().copied())
}

/// The modules that code can use without an import: those of the types and functions that every
/// module has.
const ALWAYS: [&str; 24] = [
    "prelude",
    "std/array",
    "std/char",
    "std/console",
    "std/f32",
    "std/f64",
    "std/i16",
    "std/i32",
    "std/i64",
    "std/i8",
    "std/list",
    "std/map",
    "std/number",
    "std/option",
    "std/result",
    "std/set",
    "std/string",
    "std/testing",
    "std/u16",
    "std/u32",
    "std/u64",
    "std/u8",
    "std/usize",
    "std/async",
];

/// The modules that `deriving` uses for a trait, also without an import.
const DERIVED: &[(&str, &str)] = &[
    ("Arbitrary", "std/property"),
    ("Arguments", "std/args"),
    ("Decode", "std/json"),
    ("Encode", "std/json"),
    ("FromAttribute", "std/dynamo"),
    ("FromCsv", "std/csv"),
    ("FromRow", "std/database"),
    ("Remote", "std/async"),
    ("Remote", "std/http"),
    ("Remote", "std/remote"),
    ("ToAttribute", "std/dynamo"),
];

/// The modules that files with these texts can reach. It looks at the lines that begin with
/// `import`, so it can name a module too many, for example from a comment. A module too few would
/// be an error in the program, and then all modules are used.
pub(crate) fn reached<'text>(texts: impl Iterator<Item = &'text str>) -> BTreeSet<&'static str> {
    let all: BTreeMap<&str, (&'static str, &str)> = library()
        .map(|(module, text)| (module, (module, text)))
        .collect();
    let mut left: Vec<&str> = ALWAYS.to_vec();
    for text in texts {
        left.extend(imports(text));
        let derived = DERIVED.iter().filter(|(name, _)| text.contains(name));
        left.extend(derived.map(|(_, module)| *module));
    }
    let mut reached = BTreeSet::new();
    while let Some(module) = left.pop() {
        if let Some((module, text)) = all.get(module)
            && reached.insert(*module)
        {
            left.extend(imports(text));
        }
    }
    reached
}

/// The paths after `import` at the start of a line.
fn imports(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        (words.next() == Some("import")).then(|| words.next())?
    })
}
