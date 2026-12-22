//! The file with the licenses.

use std::collections::BTreeMap;
use std::io::Write;

use super::packages::{self, Package};
use crate::Result;
use crate::files::{self, Repository};

/// Packages that come without the text of their license, and the package of the same authors, from
/// the same repository and with the same license, that has it.
const TEXT_ELSEWHERE: [(&str, &str); 4] = [
    ("alloc-stdlib", "alloc-no-stdlib"),
    ("cranelift-assembler-x64", "cranelift-codegen"),
    ("cranelift-bitset", "cranelift-codegen"),
    ("wasmtime-internal-core", "cranelift-codegen"),
];

/// Packages that build C, and the folder in them where it is, which has licenses of its own.
const C_INSIDE: [(&str, &str); 4] = [
    ("libz-sys", "src/zlib"),
    ("openssl-src", "openssl"),
    ("rdkafka-sys", "librdkafka"),
    ("zstd-sys", "zstd"),
];

/// The license of the C library that static programs contain. Rust brings version 1.2.5 of it.
const MUSL: &str = include_str!("musl.txt");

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
    }
    writeln!(out, "musl 1.2.5: MIT")?;
    let mut texts = texts(&packages)?;
    texts.insert(MUSL.trim().to_owned(), vec!["musl 1.2.5".to_owned()]);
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
    let mut texts = match source {
        None => Vec::new(),
        Some(source) => files::texts_in(&source.folder, &is_license)?,
    };
    if let Some((_, inside)) = C_INSIDE.iter().find(|(name, _)| *name == package.name) {
        texts.extend(files::texts_in(&package.folder.join(inside), &is_license)?);
    }
    if texts.is_empty() {
        return Err(format!(
            "{} {} has no file with its license: look for the text, and add it here",
            package.name, package.version
        )
        .into());
    }
    let texts = texts.iter().map(|text| text.replace("\r\n", "\n"));
    Ok(texts
        .map(|text| text.trim_matches('\n').to_owned())
        .collect())
}

fn is_license(name: &str) -> bool {
    let name = name.to_lowercase();
    NAMES.iter().any(|start| name.starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::{Package, is_license, texts_of, write};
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
            "Rich Felker, et al.",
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
    }

    #[test]
    fn names_of_license_files() {
        assert!(is_license("LICENSE-MIT") && is_license("Copying") && is_license("UNLICENSE"));
        assert!(!is_license("README.md"));
    }
}
