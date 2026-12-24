//! The `.proto` files whose messages the standard library has.

use asterion_spec::library::paths;

/// A `.proto` file that the standard library has.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Known {
    /// Its path, as an import names it.
    pub(crate) path: &'static str,
    pub(crate) text: &'static str,
    /// The module of the standard library with its messages.
    pub(crate) module: &'static str,
}

const KNOWN: [Known; 11] = [
    Known {
        path: "google/protobuf/any.proto",
        text: include_str!("../protos/google/protobuf/any.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/duration.proto",
        text: include_str!("../protos/google/protobuf/duration.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/empty.proto",
        text: include_str!("../protos/google/protobuf/empty.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/field_mask.proto",
        text: include_str!("../protos/google/protobuf/field_mask.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/struct.proto",
        text: include_str!("../protos/google/protobuf/struct.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/timestamp.proto",
        text: include_str!("../protos/google/protobuf/timestamp.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/protobuf/wrappers.proto",
        text: include_str!("../protos/google/protobuf/wrappers.proto"),
        module: paths::PROTO_KNOWN,
    },
    Known {
        path: "google/rpc/status.proto",
        text: include_str!("../protos/google/rpc/status.proto"),
        module: paths::GRPC_DETAILS,
    },
    Known {
        path: "google/rpc/error_details.proto",
        text: include_str!("../protos/google/rpc/error_details.proto"),
        module: paths::GRPC_DETAILS,
    },
    Known {
        path: "grpc/health/v1/health.proto",
        text: include_str!("../protos/grpc/health/v1/health.proto"),
        module: paths::GRPC_HEALTH,
    },
    Known {
        path: "grpc/reflection/v1/reflection.proto",
        text: include_str!("../protos/grpc/reflection/v1/reflection.proto"),
        module: paths::GRPC_REFLECTION,
    },
];

/// The file with this path, if the standard library has its messages.
pub(crate) fn known(path: &str) -> Option<Known> {
    KNOWN.into_iter().find(|known| known.path == path)
}

/// What stands at the top of a module of the standard library.
fn about(module: &str) -> &'static str {
    match module {
        paths::PROTO_KNOWN => {
            "/// The messages of `google/protobuf` that `.proto` files import: moments, lengths of time, any\n\
             /// message, and JSON."
        }
        paths::GRPC_HEALTH => {
            "/// Says whether the services of a server work, to whoever starts it or sends calls to it, such\n\
             /// as Kubernetes. `added` does it with one line."
        }
        paths::GRPC_REFLECTION => {
            "/// Tells tools such as `grpcurl` which services a server has, and what their messages are.\n\
             /// `added` does it with one line."
        }
        paths::GRPC_DETAILS => {
            "/// What programs can read about a call of gRPC that failed, as messages that all languages\n\
             /// have: `status.with_detail(...)` adds one, and `status.detail()` finds it."
        }
        _ => "",
    }
}

/// The top of a module of the standard library.
pub(crate) fn head_of(module: &str) -> String {
    format!(
        "{}\n/// `cargo xtask codegen` makes its first part from the `.proto` files in\n\
         /// `compiler/crates/asterion-proto/protos/`.\n",
        about(module)
    )
}

/// The imports that the part of a module of the standard library needs that a person wrote.
pub(crate) fn imports_of(module: &str) -> String {
    match module {
        // A function there has the name `time`.
        paths::PROTO_KNOWN => format!("import {} as clocks with Time\n", paths::TIME),
        paths::GRPC_HEALTH => format!("import {} with Duration\n", paths::TIME),
        paths::GRPC_REFLECTION => format!("import {}\n", paths::PROTO_SCHEMA),
        _ => String::new(),
    }
}

/// The paths of the files whose messages a module of the standard library has.
pub(crate) fn files_of(module: &str) -> Vec<&'static str> {
    let found = KNOWN.into_iter().filter(|known| known.module == module);
    found.map(|known| known.path).collect()
}
