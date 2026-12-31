//! The objects that only the runtime library knows from inside, such as an open file.

/// A type of the standard library: the path of its module without `std/`, and its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryType {
    /// The path of its module, such as `net/tcp`.
    pub module: &'static str,
    /// Its name, such as `Held`.
    pub name: &'static str,
}

/// Declares [`Native`] from a list: what it is, the first word of the object, and the types that it has in the library.
macro_rules! natives {
    ($($(#[$meta:meta])* $variant:ident = $code:literal is $($module:literal $name:literal),*;)*) => {
        /// What an object of the kind [`Kind::Native`](crate::Kind::Native) is.
        ///
        /// Such an object does something when nobody has it any more: it closes a file, or lets go of a task. The
        /// compiler has to know of a type that its values have one, because then an array of them shares no room
        /// (decision 0121). So whoever adds a line here says which types these are, and a test asks the compiler
        /// about each. The runtime library makes these objects only from a line of this list.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Native {
            $($(#[$meta])* $variant,)*
        }

        impl Native {
            /// All of them.
            pub const ALL: &'static [Native] = &[$(Native::$variant,)*];

            /// The first word of the object, after its mask.
            #[must_use]
            pub const fn code(self) -> u64 {
                match self {
                    $(Native::$variant => $code,)*
                }
            }

            /// The types of the standard library whose values are such an object.
            #[must_use]
            pub const fn types(self) -> &'static [LibraryType] {
                match self {
                    $(Native::$variant => &[$(LibraryType { module: $module, name: $name }),*],)*
                }
            }
        }
    };
}

natives! {
    /// A task.
    Task = 1 is "async/scope" "Task";
    /// The scope that tasks run in.
    Scope = 2 is "async/scope" "Scope";
    /// A lock.
    Lock = 3 is "async/lock" "Lock";
    /// A channel.
    Channel = 4 is "async/channel" "Channel";
    /// A publisher.
    Publisher = 5 is "async/publisher" "Publisher";
    /// The turn of the clauses of a `handle`. The compiler passes it to functions that it makes itself, and no value
    /// of a program has it.
    Turn = 6 is;
    /// An open file.
    File = 101 is "system/files/effect" "Held";
    /// A connection of TCP.
    Connection = 102 is "net/tcp" "Held";
    /// What waits for connections of TCP.
    Listener = 103 is "net/tcp" "Held";
    /// A server of HTTP.
    Server = 104 is "net/http/open" "Held";
    /// An answer of HTTP that is read.
    Stream = 105 is "net/http/open" "Held";
    /// A request that came to a server of HTTP, with its body.
    Asked = 106 is "net/http/arrival" "Held";
    /// A body of HTTP that is written.
    Writer = 107 is "net/http/open" "Held";
    /// The connections to a database.
    Pool = 108 is "database/postgres" "Held", "database/sqlite" "Held";
    /// A transaction of a database.
    Transaction = 109 is "database/handles" "Held";
    /// A process.
    Process = 110 is "system/processes/running" "Held";
    /// A server of gRPC.
    GrpcServer = 111 is "net/grpc/network" "Held";
    /// A call of gRPC.
    GrpcCall = 112 is "net/grpc/inner/link" "Held";
    /// The way through the files of a folder.
    Walk = 113 is "system/files/effect" "Held";
    /// What waits for changes of files.
    Watch = 114 is "system/files/effect" "Held";
    /// The rows of a statement of a database, which come in parts.
    Rows = 115 is "database/handles" "Held";
    /// What waits for the messages of Postgres.
    Listening = 116 is "database/postgres" "Held";
    /// A digest whose bytes come in parts.
    Digest = 201 is "crypto/digest" "Held";
    /// What packs or unpacks bytes that come in parts.
    Packer = 202 is "encoding/compress" "Held";
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::Native;
    use crate::generated::SHAPES;

    // [PRG-13]
    #[test]
    fn each_has_a_number_of_its_own_and_a_type_that_the_library_has() {
        let codes: BTreeSet<u64> = Native::ALL.iter().map(|native| native.code()).collect();
        assert_eq!(codes.len(), Native::ALL.len());
        for native in Native::ALL {
            // Only the compiler has a turn, in functions that it makes itself.
            assert_eq!(native.types().is_empty(), *native == Native::Turn);
            for ty in native.types() {
                let start = format!("{} {} ", ty.module, ty.name);
                let mut lines = SHAPES.lines();
                assert!(lines.any(|line| line.starts_with(&start)), "{start}");
            }
        }
    }
}
