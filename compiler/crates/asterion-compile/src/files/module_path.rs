//! Which module a file is (MOD-01).

/// The end of the name of a file with code.
const END: &str = ".ast";

/// The name of the file that is the module of its folder.
const OF_FOLDER: &str = "lib.ast";

/// The module of the file with the path `inside`, which starts at the folder of the modules and has
/// `/` between its parts: `domain/order` for `domain/order.ast`, and `yaml` for `yaml/lib.ast`. Only
/// `lib.ast` itself is `lib`.
#[must_use]
pub fn module_of_path(inside: &str) -> String {
    let folder = inside.strip_suffix(OF_FOLDER);
    let folder = folder.and_then(|folder| folder.strip_suffix('/'));
    let path = folder.or_else(|| inside.strip_suffix(END));
    path.unwrap_or(inside).to_owned()
}

/// The start of `path`, the path of the file of `module`, up to the folder of the modules. `None` if
/// the file is not named after its module, as a single file that is the program.
#[must_use]
pub fn root_of<'path>(path: &'path str, module: &str) -> Option<&'path str> {
    let of_folder = format!("{module}/{OF_FOLDER}");
    let own = format!("{module}{END}");
    let root = path.strip_suffix(&of_folder);
    let root = root.or_else(|| path.strip_suffix(&own));
    root.filter(|root| root.is_empty() || root.ends_with('/'))
}

/// Whether the file with this path is the module of its folder, which other files are in as well.
#[must_use]
pub fn is_module_of_folder(path: &str, module: &str) -> bool {
    path.ends_with(&format!("{module}/{OF_FOLDER}"))
}

/// The folder of the file of a module, from the folder of the modules: `yaml` for the module `yaml`
/// if its file is `yaml/lib.ast`, and nothing if it is `yaml.ast`.
pub(crate) fn folder_of<'module>(path: &str, module: &'module str) -> &'module str {
    if is_module_of_folder(path, module) {
        return module;
    }
    module.rsplit_once('/').map_or("", |(folder, _)| folder)
}

#[cfg(test)]
mod tests {
    use super::{folder_of, module_of_path, root_of};

    // [MOD-01], [FFI-01]
    #[test]
    fn the_folder_of_a_file_is_not_always_that_before_the_module() {
        assert_eq!(folder_of("/a/src/yaml/lib.ast", "yaml"), "yaml");
        assert_eq!(folder_of("/a/src/yaml.ast", "yaml"), "");
        assert_eq!(folder_of("/a/src/b/yaml.ast", "b/yaml"), "b");
        assert_eq!(folder_of("/a/src/lib.ast", "lib"), "");
    }

    // [MOD-01]
    #[test]
    fn a_file_called_lib_is_the_module_of_its_folder() {
        assert_eq!(module_of_path("domain/order.ast"), "domain/order");
        assert_eq!(module_of_path("yaml/lib.ast"), "yaml");
        assert_eq!(module_of_path("a/yaml/lib.ast"), "a/yaml");
        assert_eq!(module_of_path("lib.ast"), "lib");
        assert_eq!(module_of_path("a/mylib.ast"), "a/mylib");
    }

    // [MOD-01]
    #[test]
    fn the_folder_of_the_modules_is_known_from_one_of_them() {
        assert_eq!(root_of("/a/src/yaml/lib.ast", "yaml"), Some("/a/src/"));
        assert_eq!(root_of("/a/src/yaml/lib.ast", "yaml/lib"), Some("/a/src/"));
        assert_eq!(root_of("/a/src/yaml.ast", "yaml"), Some("/a/src/"));
        assert_eq!(root_of("lib.ast", "lib"), Some(""));
        assert_eq!(root_of("/a/hello.ast", "main"), None);
        assert_eq!(root_of("/a/domain.ast", "main"), None);
    }
}
