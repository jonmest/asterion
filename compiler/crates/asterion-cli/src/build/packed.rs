//! The files that a program carries inside itself (PRG-54).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::iter;
use std::path::{Component, Path, PathBuf};

use asterion_compile::{Compilation, Package, PackedError, Source};

use crate::build::record;
use crate::disk;
use crate::packages::lock;
use crate::program::{Code, Place, Request};

/// Compiles a program with its packed files. Also gives the hash of everything that was read: that
/// of the source files if nothing is packed.
pub(crate) fn compile(
    request: &Request<'_>,
    packages: Vec<Package>,
    places: &[Place],
) -> (Compilation, String) {
    let sources = record::sources(&packages);
    let hashes = RefCell::new(BTreeMap::new());
    let packed = |package: usize, path: &str| {
        let folder = places
            .get(package)
            .map_or(Path::new("."), |place| &place.foreign);
        let content = read(folder, path)?;
        // The same file in the same order, however often and in whatever order it is asked for.
        let name = format!("{package} {path:?}");
        hashes.borrow_mut().insert(name, lock::hash(&content));
        Ok(content)
    };
    let compile = match request.code {
        Code::Plain => asterion_compile::compile_with,
        Code::Unused => asterion_compile::check_with,
        Code::Covered => asterion_compile::compile_with_coverage,
    };
    let compilation = compile(request.library, packages, &packed);
    let hashes = hashes.into_inner();
    if hashes.is_empty() {
        return (compilation, sources);
    }
    let lines = hashes
        .into_iter()
        .map(|(name, hash)| format!("{name} {hash}"));
    let all: Vec<_> = iter::once(sources).chain(lines).collect();
    (compilation, lock::hash(all.join("\n").as_bytes()))
}

/// The content of the file at `path` in `folder`, or what is wrong with it. A path or a link that
/// leads out of the folder is refused, so that a package cannot carry other files of whoever builds
/// it.
pub(crate) fn read(folder: &Path, path: &str) -> Result<Vec<u8>, PackedError> {
    let parts = || Path::new(path).components();
    let is_inside = parts().all(|part| matches!(part, Component::Normal(_)));
    if parts().next().is_none() || !is_inside {
        return Err(PackedError::Outside);
    }
    let file = folder.join(path);
    let unreadable = |error: io::Error| PackedError::Unreadable {
        file: file.display().to_string(),
        message: error.to_string(),
    };
    let full = disk::full_path(&file).map_err(unreadable)?;
    let whole = disk::full_path(folder).map_err(unreadable)?;
    if !full.starts_with(&whole) {
        return Err(PackedError::LinkOutside);
    }
    disk::read(&full).map_err(unreadable)
}

/// The folder of the modules of the package that `source` is a file of.
pub(crate) fn folder_of(source: &Source) -> PathBuf {
    let path = Path::new(&source.path);
    let folder = asterion_compile::root_of(&source.path, &source.module).map(Path::new);
    // A single file is the module `main`, whatever its name is.
    folder.or_else(|| path.parent()).unwrap_or(path).to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use asterion_compile::{Origin, PackedError, Source};

    use super::{folder_of, read};

    // [PRG-54]
    #[test]
    fn only_files_inside_the_folder_are_read() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
        assert!(read(folder, "Cargo.toml").is_ok());
        assert!(read(folder, "src/main.rs").is_ok());
        for path in [
            "",
            ".",
            "..",
            "/etc/passwd",
            "../../Cargo.toml",
            "src/../../x",
        ] {
            assert_eq!(read(folder, path), Err(PackedError::Outside), "{path}");
        }
        for path in ["src", "missing.txt"] {
            let problem = read(folder, path);
            assert!(
                matches!(problem, Err(PackedError::Unreadable { .. })),
                "{path}"
            );
        }
    }

    // [PRG-54]
    #[test]
    fn the_folder_of_the_modules_is_known_from_one_of_them() {
        let folder = |path: &str, module: &str| {
            folder_of(&Source {
                path: path.to_owned(),
                module: module.to_owned(),
                text: String::new(),
                origin: Origin::Source,
            })
        };
        assert_eq!(
            folder("/a/src/shop/order.ast", "shop/order"),
            Path::new("/a/src")
        );
        assert_eq!(folder("/a/src/shop/lib.ast", "shop"), Path::new("/a/src"));
        assert_eq!(folder("/a/hello.ast", "main"), Path::new("/a"));
    }
}
