//! `std/cloud/storage` with each of its storages (PRG-285 to PRG-294). What the client sends to a server and how
//! it reads the answers is tested in `tests/conformance/`, without a server.
//!
//! With `ASTERION_TEST_STORAGE`, the address, the bucket, the region, the name of the key, and the secret of a real
//! server with spaces between them, the story, the ten programs, and the programs made at random run with it as
//! well, and have to print the same. Everything whose key begins with `story/`, `ten/`, `random/`, or `checks/` is removed
//! from the bucket. `ASTERION_TEST_STORAGE_LACKS` names what the server does not do: `conditions`, or `within`, which is
//! an object whose key others go on with. `just check-storage` starts servers for them, and the last lines of `just
//! test` say whether these tests ran.

mod running;
mod server;
