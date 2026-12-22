//! The files of the standard library, which are inside the compiler.

pub(crate) const PRELUDE: &str = include_str!("../../../../stdlib/src/prelude.ast");

/// The other modules of the standard library.
pub(crate) const LIBRARY: &[(&str, &str)] = &[
    ("std/args", include_str!("../../../../stdlib/src/args.ast")),
    (
        "std/packed",
        include_str!("../../../../stdlib/src/packed.ast"),
    ),
    ("std/path", include_str!("../../../../stdlib/src/path.ast")),
    (
        "std/option",
        include_str!("../../../../stdlib/src/option.ast"),
    ),
    (
        "std/result",
        include_str!("../../../../stdlib/src/result.ast"),
    ),
    ("std/list", include_str!("../../../../stdlib/src/list.ast")),
    ("std/map", include_str!("../../../../stdlib/src/map.ast")),
    ("std/set", include_str!("../../../../stdlib/src/set.ast")),
    (
        "std/decimal",
        include_str!("../../../../stdlib/src/decimal.ast"),
    ),
    (
        "std/array",
        include_str!("../../../../stdlib/src/array.ast"),
    ),
    (
        "std/async",
        include_str!("../../../../stdlib/src/async.ast"),
    ),
    ("std/aws", include_str!("../../../../stdlib/src/aws.ast")),
    (
        "std/clock",
        include_str!("../../../../stdlib/src/clock.ast"),
    ),
    (
        "std/compress",
        include_str!("../../../../stdlib/src/compress.ast"),
    ),
    (
        "std/compress/zip",
        include_str!("../../../../stdlib/src/compress/zip.ast"),
    ),
    (
        "std/console",
        include_str!("../../../../stdlib/src/console.ast"),
    ),
    ("std/csv", include_str!("../../../../stdlib/src/csv.ast")),
    (
        "std/crypto",
        include_str!("../../../../stdlib/src/crypto.ast"),
    ),
    (
        "std/crypto/aead",
        include_str!("../../../../stdlib/src/crypto/aead.ast"),
    ),
    (
        "std/crypto/agreement",
        include_str!("../../../../stdlib/src/crypto/agreement.ast"),
    ),
    (
        "std/crypto/digest",
        include_str!("../../../../stdlib/src/crypto/digest.ast"),
    ),
    (
        "std/crypto/keys",
        include_str!("../../../../stdlib/src/crypto/keys.ast"),
    ),
    (
        "std/crypto/signature",
        include_str!("../../../../stdlib/src/crypto/signature.ast"),
    ),
    (
        "std/crypto/token",
        include_str!("../../../../stdlib/src/crypto/token.ast"),
    ),
    (
        "std/dynamo",
        include_str!("../../../../stdlib/src/dynamo.ast"),
    ),
    ("std/env", include_str!("../../../../stdlib/src/env.ast")),
    (
        "std/files",
        include_str!("../../../../stdlib/src/files.ast"),
    ),
    (
        "std/foreign",
        include_str!("../../../../stdlib/src/foreign.ast"),
    ),
    ("std/http", include_str!("../../../../stdlib/src/http.ast")),
    (
        "std/http/around",
        include_str!("../../../../stdlib/src/http/around.ast"),
    ),
    (
        "std/http/client",
        include_str!("../../../../stdlib/src/http/client.ast"),
    ),
    (
        "std/http/events",
        include_str!("../../../../stdlib/src/http/events.ast"),
    ),
    (
        "std/http/fields",
        include_str!("../../../../stdlib/src/http/fields.ast"),
    ),
    (
        "std/http/form",
        include_str!("../../../../stdlib/src/http/form.ast"),
    ),
    (
        "std/http/route",
        include_str!("../../../../stdlib/src/http/route.ast"),
    ),
    (
        "std/http/socket",
        include_str!("../../../../stdlib/src/http/socket.ast"),
    ),
    (
        "std/http/url",
        include_str!("../../../../stdlib/src/http/url.ast"),
    ),
    ("std/log", include_str!("../../../../stdlib/src/log.ast")),
    (
        "std/metrics",
        include_str!("../../../../stdlib/src/metrics.ast"),
    ),
    ("std/net", include_str!("../../../../stdlib/src/net.ast")),
    (
        "std/objects",
        include_str!("../../../../stdlib/src/objects.ast"),
    ),
    (
        "std/objects/folder",
        include_str!("../../../../stdlib/src/objects/folder.ast"),
    ),
    (
        "std/objects/links",
        include_str!("../../../../stdlib/src/objects/links.ast"),
    ),
    (
        "std/objects/memory",
        include_str!("../../../../stdlib/src/objects/memory.ast"),
    ),
    (
        "std/objects/requests",
        include_str!("../../../../stdlib/src/objects/requests.ast"),
    ),
    (
        "std/objects/server",
        include_str!("../../../../stdlib/src/objects/server.ast"),
    ),
    (
        "std/postgres",
        include_str!("../../../../stdlib/src/postgres.ast"),
    ),
    (
        "std/remote",
        include_str!("../../../../stdlib/src/remote.ast"),
    ),
    (
        "std/crypto/password",
        include_str!("../../../../stdlib/src/crypto/password.ast"),
    ),
    (
        "std/random",
        include_str!("../../../../stdlib/src/random.ast"),
    ),
    (
        "std/regex",
        include_str!("../../../../stdlib/src/regex.ast"),
    ),
    (
        "std/string",
        include_str!("../../../../stdlib/src/string.ast"),
    ),
    (
        "std/trace",
        include_str!("../../../../stdlib/src/trace.ast"),
    ),
    (
        "std/kafka",
        include_str!("../../../../stdlib/src/kafka.ast"),
    ),
    ("std/uuid", include_str!("../../../../stdlib/src/uuid.ast")),
    (
        "std/testing",
        include_str!("../../../../stdlib/src/testing.ast"),
    ),
    (
        "std/number",
        include_str!("../../../../stdlib/src/number.ast"),
    ),
    ("std/i8", include_str!("../../../../stdlib/src/i8.ast")),
    ("std/i16", include_str!("../../../../stdlib/src/i16.ast")),
    ("std/char", include_str!("../../../../stdlib/src/char.ast")),
    ("std/json", include_str!("../../../../stdlib/src/json.ast")),
    ("std/i32", include_str!("../../../../stdlib/src/i32.ast")),
    ("std/i64", include_str!("../../../../stdlib/src/i64.ast")),
    ("std/u8", include_str!("../../../../stdlib/src/u8.ast")),
    ("std/u16", include_str!("../../../../stdlib/src/u16.ast")),
    ("std/u32", include_str!("../../../../stdlib/src/u32.ast")),
    ("std/u64", include_str!("../../../../stdlib/src/u64.ast")),
    (
        "std/usize",
        include_str!("../../../../stdlib/src/usize.ast"),
    ),
    ("std/f32", include_str!("../../../../stdlib/src/f32.ast")),
    ("std/f64", include_str!("../../../../stdlib/src/f64.ast")),
];

/// The standard library that the compiler brings: the path and the text of each module, in a
/// fixed order.
pub fn library() -> impl Iterator<Item = (&'static str, &'static str)> {
    [("prelude", PRELUDE)]
        .into_iter()
        .chain(LIBRARY.iter().copied())
}
