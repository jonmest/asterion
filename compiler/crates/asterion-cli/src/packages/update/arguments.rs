//! What `asterion update` is asked to do.

use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;

use crate::disk;
use crate::packages::manifest;
use crate::packages::version::Requirement;

/// The arguments of `asterion update`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Wanted {
    /// The folder of the program.
    pub(crate) folder: PathBuf,
    /// The packages to update. None means all of them.
    pub(crate) names: Vec<Named>,
    /// The packages that may change more than their versions say.
    pub(crate) accepted: Vec<String>,
}

/// A package to update.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) name: String,
    /// What `asterion.toml` will ask for, as in `json@2`.
    pub(crate) version: Option<Requirement>,
}

/// An argument that is neither a folder nor a package.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ArgumentError {
    /// It is no name of a package, with or without a version.
    Package(String),
    /// It is a second folder.
    Folder(String),
    /// It names a package again.
    Twice(String),
}

impl Display for ArgumentError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(text) => write!(
                f,
                "`{text}` is not a package, such as `json` or `json@2`. A folder is written with \
                 `/`, such as `./shop`"
            ),
            Self::Folder(text) => write!(f, "`{text}` is a second folder: name only one"),
            Self::Twice(name) => write!(f, "`{name}` is named twice"),
        }
    }
}

impl Wanted {
    /// Reads the arguments. One with `/`, and `.` and `..`, is the folder of the program. No name
    /// of a package looks like that (PKG-02).
    pub(crate) fn read(
        arguments: impl IntoIterator<Item = String>,
        accepted: Vec<String>,
    ) -> Result<Self, ArgumentError> {
        let mut folder = None;
        let mut names: Vec<Named> = Vec::new();
        for text in arguments {
            if text.contains('/') || text == "." || text == ".." {
                if folder.is_some() {
                    return Err(ArgumentError::Folder(text));
                }
                folder = Some(PathBuf::from(text));
            } else {
                let Some(package) = Named::read(&text) else {
                    return Err(ArgumentError::Package(text));
                };
                if names.iter().any(|other| other.name == package.name) {
                    return Err(ArgumentError::Twice(package.name));
                }
                names.push(package);
            }
        }
        Ok(Self {
            folder: folder.unwrap_or_else(|| PathBuf::from(".")),
            names,
            accepted,
        })
    }

    /// The first name that is also that of a folder with a package, below the folder of the program.
    pub(crate) fn named_folder(&self) -> Option<&str> {
        let mut names = self.names.iter().map(|named| &*named.name);
        names.find(|name| disk::is_file(&self.folder.join(name).join(manifest::FILE)))
    }
}

impl Named {
    fn read(text: &str) -> Option<Self> {
        let (name, version) = match text.split_once('@') {
            Some((name, version)) => (name, Some(Requirement::parse(version)?)),
            None => (text, None),
        };
        manifest::check_name(name).ok()?;
        Some(Self {
            name: name.to_owned(),
            version,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{ArgumentError, Wanted};

    // [PKG-15]
    #[test]
    fn a_folder_has_a_slash_and_a_package_does_not() {
        let read = |arguments: &[&str]| {
            let arguments = arguments.iter().map(|text| (*text).to_owned());
            Wanted::read(arguments, Vec::new())
        };
        let nothing = read(&[]).unwrap();
        assert_eq!(nothing.folder, Path::new("."));
        assert_eq!(nothing.names, []);
        let some = read(&["json", "./shop", "ui@0.4"]).unwrap();
        assert_eq!(some.folder, Path::new("./shop"));
        let names = some.names.iter();
        let names: Vec<_> = names
            .map(|named| {
                (
                    named.name.as_str(),
                    named.version.as_ref().map(ToString::to_string),
                )
            })
            .collect();
        assert_eq!(names, [("json", None), ("ui", Some("0.4".to_owned()))]);
        for wrong in ["json@", "json@x", "Json", "json@0"] {
            assert_eq!(
                read(&[wrong]),
                Err(ArgumentError::Package(wrong.to_owned()))
            );
        }
        assert_eq!(
            read(&["json", "json@2"]),
            Err(ArgumentError::Twice("json".to_owned()))
        );
        assert_eq!(
            read(&["./a", ".."]),
            Err(ArgumentError::Folder("..".to_owned()))
        );
    }
}
