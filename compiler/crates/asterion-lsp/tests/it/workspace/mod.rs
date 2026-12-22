//! Questions about a workspace of several packages: renaming, uses, imports that are written, and
//! fixes. Each test applies what the server answers, and compiles the result.

mod completing;
mod dependents;
mod fixing;
mod indexes;
mod moving;
mod renaming;
mod uses;
mod world;
