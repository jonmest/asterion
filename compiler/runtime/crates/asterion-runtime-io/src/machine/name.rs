//! What a program calls itself where others see it, such as in the list of the clients of a server
//! (PRG-130).

use std::path::Path;
use std::sync::OnceLock;
use std::{env, fs};

/// The name of every program in the folder that `asterion build` makes, which says nothing.
const BUILT: &str = "main";
const BUILT_IN: &str = "dist";

/// The name of the program: that of its file, such as `billing`.
#[must_use]
pub fn of_program() -> String {
    static PROGRAM: OnceLock<String> = OnceLock::new();
    PROGRAM
        .get_or_init(|| named(&env::current_exe().unwrap_or_default()))
        .clone()
}

/// The name of the program and that of the machine, such as `billing@billing-7f9c`.
#[must_use]
pub fn of_program_and_machine() -> String {
    static MACHINE: OnceLock<String> = OnceLock::new();
    let host = MACHINE.get_or_init(|| {
        fs::read_to_string("/proc/sys/kernel/hostname")
            .unwrap_or_default()
            .trim()
            .to_owned()
    });
    format!("{}@{host}", of_program())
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

    use super::{named, of_program, of_program_and_machine};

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

    // [PRG-130]
    #[test]
    fn the_program_and_machine_names_stay_the_same() {
        assert_eq!(of_program(), of_program());
        assert_eq!(of_program_and_machine(), of_program_and_machine());
        assert!(of_program_and_machine().starts_with(&format!("{}@", of_program())));
    }
}
