//! The `.proto` files whose messages the standard library has.

use asterion_spec::library::paths;

/// A `.proto` file that the standard library has.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Known {
    /// Its path, as an import names it.
    pub(crate) path: &'static str,
    pub(crate) text: &'static str,
    /// The module of the standard library with the code of its messages.
    part: &'static str,
    /// The module from which packages import them. Without one, only the library itself uses them,
    /// and a package that needs the file has a copy of its own.
    pub(crate) index: Option<&'static str>,
}

impl Known {
    /// The module from which the code of others imports the messages.
    pub(crate) fn module(&self) -> &'static str {
        self.index.unwrap_or(self.part)
    }
}

/// A file of Google that every program that reads `.proto` files has.
macro_rules! google {
    ($path:literal, $part:expr) => {
        Known {
            path: $path,
            text: include_str!(concat!("../protos/", $path)),
            part: $part,
            index: Some(paths::PROTO_WELL_KNOWN),
        }
    };
}

const KNOWN: [Known; 9] = [
    google!(
        "google/protobuf/any.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/duration.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/empty.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/field_mask.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/struct.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/timestamp.proto",
        paths::PROTO_WELL_KNOWN_MESSAGES
    ),
    google!(
        "google/protobuf/wrappers.proto",
        paths::PROTO_WELL_KNOWN_WRAPPERS
    ),
    Known {
        path: "google/rpc/status.proto",
        text: include_str!("../protos/google/rpc/status.proto"),
        part: paths::GRPC_STATUS_MESSAGE,
        index: None,
    },
    Known {
        path: "grpc/health/v1/health.proto",
        text: include_str!("../protos/grpc/health/v1/health.proto"),
        part: paths::GRPC_HEALTH_MESSAGES,
        index: None,
    },
];

/// The modules of the standard library that are made from `.proto` files.
pub const MODULES: [&str; 4] = [
    paths::PROTO_WELL_KNOWN_MESSAGES,
    paths::PROTO_WELL_KNOWN_WRAPPERS,
    paths::GRPC_STATUS_MESSAGE,
    paths::GRPC_HEALTH_MESSAGES,
];

/// The file with this path, if packages can import its messages from the standard library.
pub(crate) fn known(path: &str) -> Option<Known> {
    KNOWN
        .into_iter()
        .find(|known| known.path == path && known.index.is_some())
}

/// The text of a file that the standard library has, also if only for itself.
pub(crate) fn text(path: &str) -> Option<String> {
    let found = KNOWN.into_iter().find(|known| known.path == path)?;
    Some(found.text.to_owned())
}

/// The top of a module of the standard library.
pub(crate) fn head_of(module: &str) -> String {
    let about = match module {
        paths::PROTO_WELL_KNOWN_MESSAGES => {
            "The messages of `google/protobuf`, but for those around plain values."
        }
        paths::PROTO_WELL_KNOWN_WRAPPERS => {
            "The messages of `google/protobuf` around plain values, which can be missing."
        }
        paths::GRPC_STATUS_MESSAGE => {
            "The status of a call of gRPC with its details, as a message."
        }
        paths::GRPC_HEALTH_MESSAGES => "The service with which others ask whether a server works.",
        _ => "",
    };
    let from = "`cargo xtask codegen` makes this module from the `.proto` files in\n\
        /// `compiler/crates/asterion-proto/protos/`.";
    format!("/// {about}\n/// {from}\n")
}

/// The paths of the files whose messages are in a module of the standard library.
pub(crate) fn files_of(module: &str) -> Vec<&'static str> {
    let found = KNOWN.into_iter().filter(|known| known.part == module);
    found.map(|known| known.path).collect()
}

/// The paths of the files whose messages are imported from a module of the standard library.
pub(crate) fn imported_from(module: &str) -> Vec<&'static str> {
    let found = KNOWN.into_iter().filter(|known| known.module() == module);
    found.map(|known| known.path).collect()
}
