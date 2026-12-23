//! The files of the library in folders whose module is an index (MOD-33), which are inside the
//! compiler.

/// The files of each folder.
pub(super) const FOLDERS: &[(&str, &str)] = &[
    (
        "std/yaml/anchors",
        include_str!("../../../../../stdlib/src/yaml/anchors.ast"),
    ),
    (
        "std/yaml/block_text",
        include_str!("../../../../../stdlib/src/yaml/block_text.ast"),
    ),
    (
        "std/yaml/blocks",
        include_str!("../../../../../stdlib/src/yaml/blocks.ast"),
    ),
    (
        "std/yaml/cursor",
        include_str!("../../../../../stdlib/src/yaml/cursor.ast"),
    ),
    (
        "std/yaml/flow",
        include_str!("../../../../../stdlib/src/yaml/flow.ast"),
    ),
    (
        "std/yaml/lib",
        include_str!("../../../../../stdlib/src/yaml/lib.ast"),
    ),
    (
        "std/yaml/lines",
        include_str!("../../../../../stdlib/src/yaml/lines.ast"),
    ),
    (
        "std/yaml/maps",
        include_str!("../../../../../stdlib/src/yaml/maps.ast"),
    ),
    (
        "std/yaml/parser",
        include_str!("../../../../../stdlib/src/yaml/parser.ast"),
    ),
    (
        "std/yaml/plain",
        include_str!("../../../../../stdlib/src/yaml/plain.ast"),
    ),
    (
        "std/yaml/quoted",
        include_str!("../../../../../stdlib/src/yaml/quoted.ast"),
    ),
    (
        "std/yaml/writer",
        include_str!("../../../../../stdlib/src/yaml/writer.ast"),
    ),
];
