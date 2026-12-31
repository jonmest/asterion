//! The file with the licenses.

use std::collections::BTreeMap;
use std::io::Write;

use super::packages::{self, Package};
use crate::Result;
use crate::files::{self, Depth, Repository};

/// Packages that come without the text of their license, and the package of the same authors, from
/// the same repository and with the same license, that has it.
const TEXT_ELSEWHERE: [(&str, &str); 5] = [
    ("alloc-stdlib", "alloc-no-stdlib"),
    ("cranelift-assembler-x64", "cranelift-codegen"),
    ("cranelift-bitset", "cranelift-codegen"),
    ("rdkafka-sys", "rdkafka"),
    ("wasmtime-internal-core", "cranelift-codegen"),
];

/// A C library whose code a package brings along.
pub(super) struct Library {
    package: &'static str,
    pub(super) name: &'static str,
    pub(super) license: &'static str,
    /// The file with the texts of its licenses, in the folder of the package. `None` if nobody asks for one.
    file: Option<&'static str>,
}

/// The C libraries in the start programs, whose licenses are not those of their packages.
/// `librdkafka` names those of the code that it took from others too, such as lz4 and snappy.
const LIBRARIES: [Library; 5] = [
    Library {
        package: "openssl-src",
        name: "OpenSSL",
        license: "Apache-2.0",
        file: Some("openssl/LICENSE.txt"),
    },
    Library {
        package: "rdkafka-sys",
        name: "librdkafka",
        license: "BSD-2-Clause and those in its text",
        file: Some("librdkafka/LICENSES.txt"),
    },
    Library {
        package: "libsqlite3-sys",
        name: "SQLite",
        license: "public domain",
        file: None,
    },
    Library {
        package: "libz-sys",
        name: "zlib",
        license: "Zlib",
        file: Some("src/zlib/LICENSE"),
    },
    Library {
        package: "zstd-sys",
        name: "zstd",
        license: "BSD-3-Clause",
        file: Some("zstd/LICENSE"),
    },
];

/// C code in the start programs that no package brings along.
pub(super) struct Copied {
    pub(super) name: &'static str,
    pub(super) license: &'static str,
    text: &'static str,
}

/// The C library that static programs contain, of which Rust brings version 1.2.5, and what has its files in this
/// repository: ML-KEM (decision 0067), and the functions of LLVM for memory (decision 0133).
pub(super) const COPIED: [Copied; 3] = [
    Copied {
        name: "LLVM libc 23.1.8",
        license: "Apache-2.0 WITH LLVM-exception",
        text: include_str!(
            "../../../../runtime/crates/asterion-runtime-memory/llvm-libc/LICENSE.TXT"
        ),
    },
    Copied {
        name: "mlkem-native 2.1.0",
        license: "Apache-2.0 OR ISC OR MIT",
        text: include_str!(
            "../../../../runtime/crates/asterion-runtime-mlkem/mlkem-native/LICENSE"
        ),
    },
    Copied {
        name: "musl 1.2.5",
        license: "MIT",
        text: include_str!("musl.txt"),
    },
];

const START: &str = "\
Asterion contains the packages of other authors below, each under the licenses beside it. The same
is true for the programs that `asterion build` makes for Linux, which contain a start program. The
texts of the licenses follow. Those of the standard library of Rust are in LICENSES-RUST.html.

";

const LINE: &str = "\
================================================================================
";

/// The starts of the names of files with licenses, in small letters.
const NAMES: [&str; 5] = ["license", "license", "copying", "copyright", "unlicense"];

/// The texts of licenses, each with the packages that it belongs to.
type Texts = BTreeMap<String, Vec<String>>;

/// Writes the licenses of everything that is inside the programs of a release.
pub(crate) fn write(repository: &Repository, out: &mut impl Write) -> Result<()> {
    write!(out, "{START}")?;
    let packages: Vec<Package> = packages::find(repository)?.into_iter().collect();
    for package in &packages {
        let Package { name, version, .. } = package;
        writeln!(out, "{name} {version}: {}", package.license)?;
        if let Some(Library { name, license, .. }) = library_of(package)? {
            writeln!(out, "{name} in {}: {license}", package.name)?;
        }
    }
    let mut texts = texts(&packages)?;
    for Copied {
        name,
        license,
        text,
    } in COPIED
    {
        writeln!(out, "{name}: {license}")?;
        texts.insert(text.trim().to_owned(), vec![name.to_owned()]);
    }
    let mut texts: Vec<_> = texts.into_iter().map(|(text, of)| (of, text)).collect();
    texts.sort();
    for (of, text) in texts {
        write!(out, "\n{LINE}{}\n{LINE}\n{text}\n", of.join(", "))?;
    }
    Ok(())
}

fn texts(packages: &[Package]) -> Result<Texts> {
    let mut found = Texts::new();
    for package in packages {
        for text in texts_of(package, packages)? {
            let of = found.entry(text).or_default();
            of.push(format!("{} {}", package.name, package.version));
        }
        if let Some(library) = library_of(package)?
            && let Some(file) = library.file
        {
            let text = files::text(&package.folder.join(file))?;
            let of = found.entry(plain(&text)).or_default();
            of.push(library.name.to_owned());
        }
    }
    Ok(found)
}

fn texts_of(package: &Package, packages: &[Package]) -> Result<Vec<String>> {
    let elsewhere = TEXT_ELSEWHERE
        .iter()
        .find(|(name, _)| *name == package.name);
    let source = match elsewhere {
        None => Some(package),
        Some((_, other)) => packages
            .iter()
            .find(|found| found.name == *other && found.license == package.license),
    };
    // A package can have code of others in it, whose license is beside that code. Those of a C library are
    // in one file, and the library has parts that no program contains.
    let depth = if library_of(package)?.is_some() {
        Depth::One
    } else {
        Depth::All
    };
    let texts = match source {
        None => Vec::new(),
        Some(source) => files::texts_in(&source.folder, depth, &is_license)?,
    };
    if texts.is_empty() {
        return Err(format!(
            "{} {} has no file with its license: look for the text, and add it here",
            package.name, package.version
        )
        .into());
    }
    Ok(texts.iter().map(|text| plain(text)).collect())
}

/// A text without line breaks at its ends, and with the same line breaks everywhere.
fn plain(text: &str) -> String {
    text.replace("\r\n", "\n").trim_matches('\n').to_owned()
}

/// The C library that `package` brings along. An error if it has to bring one that is not known.
pub(super) fn library_of(package: &Package) -> Result<Option<&'static Library>> {
    let library = LIBRARIES
        .iter()
        .find(|library| library.package == package.name);
    if library.is_none() && packages::is_source(&package.name) {
        return Err(format!(
            "{} is the code of a C library: look for the text of its license, and add it here",
            package.name
        )
        .into());
    }
    Ok(library)
}

fn is_license(name: &str) -> bool {
    let name = name.to_lowercase();
    NAMES.iter().any(|start| name.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::{Package, is_license, library_of, texts_of, write};
    use crate::files::{self, Repository};

    #[test]
    fn every_package_of_a_release_has_the_text_of_its_license() {
        let mut out = Vec::new();
        write(&Repository::find().unwrap(), &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        for part in [
            "\nclap 4.",
            "\nring 0.17",
            "\nmusl 1.2.5: MIT\n",
            "\nmlkem-native 2.1.0: Apache-2.0 OR ISC OR MIT\n",
            "Rich Felker, et al.",
            "\nOpenSSL in openssl-src: Apache-2.0\n",
            "\nlibrdkafka in rdkafka-sys: ",
            "Magnus Edenhill",
            "LZ4 Library",
            "Jean-loup Gailly",
            "\nSQLite in libsqlite3-sys: public domain\n",
            // Code of others inside of `ring` and `tracing-core`.
            "the fiat-crypto authors",
            "Mathijs van de Nes",
        ] {
            assert!(text.contains(part), "{part}");
        }
        assert!(!text.contains("\nproptest "), "only tests use it");
    }

    #[test]
    fn a_package_without_a_text_is_an_error() {
        let repository = Repository::find().unwrap();
        let folder = files::temporary_folder(&repository, "license_missing").unwrap();
        let package = Package {
            name: "a".to_owned(),
            version: "1.0.0".to_owned(),
            license: "MIT".to_owned(),
            folder: folder.clone(),
        };
        let packages = [package];
        let [package] = &packages;
        assert!(texts_of(package, &packages).is_err());
        files::write_file(&folder.join("LICENSE-MIT.md"), "\nfree\r\nto use\n").unwrap();
        assert_eq!(texts_of(package, &packages).unwrap(), ["free\nto use"]);
        let source = Package {
            name: "a-src".to_owned(),
            ..package.clone()
        };
        assert!(library_of(&source).is_err() && library_of(package).unwrap().is_none());
    }

    #[test]
    fn names_of_license_files() {
        assert!(is_license("LICENSE-MIT") && is_license("Copying") && is_license("UNLICENSE"));
        assert!(!is_license("README.md"));
    }
}
