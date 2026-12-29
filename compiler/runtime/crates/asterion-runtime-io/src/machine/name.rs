//! What a program calls itself where others see it, such as in the list of the clients of a server
//! (PRG-130).

use std::path::Path;
use std::{env, fs};

/// The name of every program in the folder that `asterion build` makes, which says nothing.
const BUILT: &str = "main";
const BUILT_IN: &str = "dist";

/// The name of the program: that of its file, such as `billing`.
#[must_use]
pub fn of_program() -> String {
    named(&env::current_exe().unwrap_or_default())
}

/// The name of the program and that of the machine, such as `billing@billing-7f9c`.
#[must_use]
pub fn of_program_and_machine() -> String {
    let host = fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    format!("{}@{}", of_program(), host.trim())
}

/// The name for the program at `path`.
fn named(path: &Path) -> String {
    let mut parts = path.iter().rev().filter_map(|part| part.to_str());
    let name = parts.next().unwrap_or("asterion");
    if name != BUILT {
        return name.to_owned();
    }
    let mut folders = parts.skip_while(|folder| *folder == BUILT_IN);
    let folder = folders.next().filter(|folder| *folder != "/");
    folder.unwrap_or(name).to_owned()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::named;

    // [PRG-128] [PRG-130]
    #[test]
    fn a_program_has_its_name_or_that_of_its_folder() {
        for (path, name) in [
            ("/usr/bin/billing", "billing"),
            ("/home/ada/billing/dist/main", "billing"),
            ("/app/main", "app"),
            ("/main", "main"),
            ("", "asterion"),
        ] {
            assert_eq!(named(Path::new(path)), name, "{path}");
        }
    }
}
