//! Bytes in a smaller form: files of the projects of brotli and zstd, files that other programs made
//! (`compress/make.py`), and the same files with a part missing or a bit changed.

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

/// How many bytes a file has at most that is also tried with mistakes.
const MOST_FOR_MISTAKES: usize = 10_000;

fn suite() -> Suite {
    let mut cases = brotli();
    cases.extend(zstd());
    cases.extend(made());
    Suite {
        name: "compress",
        in_pages: false,
        cases,
    }
}

fn case(operation: &str, name: &str, form: &str, bytes: &[u8], right: Right) -> Case {
    let fields = [operation.as_bytes(), form.as_bytes(), bytes];
    Case::new(format!("{name} {operation}"), &fields, right)
}

/// `quickfox.compressed` belongs to `quickfox`, and `x.compressed.01` to `x`. Two files that are
/// large and simple are made here, and of two others we only know that they are right.
fn brotli() -> Vec<Case> {
    const FOLDER: &str = "compress/brotli/tests/testdata";
    let files = upstream::files(FOLDER);
    let packed = files.iter().filter_map(|file| {
        let (plain, _) = file.split_once(".compressed")?;
        let content = match plain {
            "quickfox_repeated" => {
                Some(upstream::bytes(&format!("{FOLDER}/quickfox")).repeat(4096))
            }
            "zeros" => Some(vec![0; 262_144]),
            _ if files.iter().any(|file| file == plain) => {
                Some(upstream::bytes(&format!("{FOLDER}/{plain}")))
            }
            _ => None,
        };
        let right = content.map_or(Right::Taken, |plain| Right::Text(program::hex(&plain)));
        let bytes = upstream::bytes(&format!("{FOLDER}/{file}"));
        Some(case(
            "unpack",
            &format!("brotli/{file}"),
            "Brotli",
            &bytes,
            right,
        ))
    });
    packed.collect()
}

/// The project has files that have to be taken and others that have to be refused.
fn zstd() -> Vec<Case> {
    let folders = [
        ("golden-decompression", true),
        ("golden-decompression-errors", false),
    ];
    let cases = folders.into_iter().flat_map(|(folder, is_right)| {
        let folder = format!("compress/zstd/tests/{folder}");
        upstream::files(&folder).into_iter().map(move |file| {
            let bytes = upstream::bytes(&format!("{folder}/{file}"));
            let right = if is_right {
                Right::Taken
            } else {
                Right::Refused
            };
            case("unpack", &format!("zstd/{file}"), "Zstd", &bytes, right)
        })
    });
    cases.collect()
}

fn made() -> Vec<Case> {
    let list = upstream::text("compress/made/list.txt");
    let mut chance = Chance::new(19);
    let mut cases = Vec::new();
    for line in list.lines().filter(|line| !line.starts_with('#')) {
        let [name, form, plain] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let bytes = upstream::bytes(&format!("compress/made/{name}"));
        let content = (!["-", "?"].contains(&plain))
            .then(|| program::hex(&upstream::bytes(&format!("compress/made/{plain}.plain"))));
        for operation in ["unpack", "unpack in parts"] {
            let right = match &content {
                Some(content) => Right::Text(content.clone()),
                None if plain == "-" => Right::Refused,
                None => Right::Either,
            };
            cases.push(case(operation, name, form, &bytes, right));
        }
        let Some(content) = content.filter(|_| bytes.len() <= MOST_FOR_MISTAKES) else {
            continue;
        };
        if content.len() > 2000 {
            cases.push(case("unpack 1000", name, form, &bytes, Right::Refused));
        }
        cases.extend(broken(name, form, &bytes, &content, &mut chance));
    }
    for form in ["Gzip", "Zlib", "Deflate", "Zstd", "Brotli"] {
        for plain in ["empty", "one", "text", "noise", "zeros", "both"] {
            let bytes = upstream::bytes(&format!("compress/made/{plain}.plain"));
            for operation in ["pack", "pack fast", "pack small"] {
                let right = Right::Text(program::hex(&bytes));
                cases.push(case(
                    operation,
                    &format!("{plain} {form}"),
                    form,
                    &bytes,
                    right,
                ));
            }
        }
    }
    cases
}

/// The first bytes of a file only, which have to be refused, and the file with one bit changed. If
/// the form has a check, that is refused or changes nothing.
fn broken(name: &str, form: &str, bytes: &[u8], content: &str, chance: &mut Chance) -> Vec<Case> {
    let has_check = form == "Gzip" || form == "Zlib";
    // Two members or frames are whole without the second one.
    let has_parts = name.contains("member") || name.contains("frame");
    let mut cases = Vec::new();
    for index in 0..12 {
        let count = chance.below(bytes.len());
        let right = if has_parts {
            Right::Either
        } else {
            Right::Refused
        };
        let label = format!("{name} {index}, the first {count} bytes,");
        cases.push(case("unpack", &label, form, &bytes[..count], right));

        let (at, bit) = (chance.below(bytes.len()), chance.below(8));
        let mut changed = bytes.to_vec();
        changed[at] ^= 1 << bit;
        let label = format!("{name} {index}, bit {bit} of byte {at} changed,");
        let right = if has_check {
            Right::RefusedOr(content.to_owned())
        } else {
            Right::Either
        };
        cases.push(case("unpack", &label, form, &changed, right));
    }
    cases
}

#[test]
fn smaller_bytes_in_native_programs() {
    report::check(&suite(), Target::Native);
}
