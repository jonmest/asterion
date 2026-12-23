//! Zip files: those that the tests of Go have, and those of `zip/make.py`, which other programs made
//! or which want to do harm.

use serde_json::{Value, json};

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::{upstream, values};

fn suite() -> Suite {
    let mut cases = of_go();
    let list: Value = serde_json::from_slice(&upstream::bytes("zip/made/list.json")).unwrap();
    for (name, files) in list.as_object().unwrap() {
        let bytes = upstream::bytes(&format!("zip/made/{name}"));
        let right = if files.is_null() {
            Right::Refused
        } else {
            Right::Json(files.clone())
        };
        cases.push(Case::new(name, &[b"read", &bytes], right));
    }
    let files = json!({"a.txt": "tea", "é/日本.txt": "cake ".repeat(500), "empty": "", "dir/": ""});
    let words = values::words(&files);
    let written = Case::new("written", &[b"write", words.as_bytes()], Right::Json(files));
    cases.push(written);
    for name in ["../evil", "/evil", "", "a//b", "a/./b", "C:\\evil", "a\0b"] {
        let words = values::words(&json!({ name: "x" }));
        let label = format!("written with the name {name:?}");
        let fields: [&[u8]; 2] = [b"write", words.as_bytes()];
        cases.push(Case::new(label, &fields, Right::Refused));
    }
    Suite {
        name: "zip",
        in_pages: false,
        cases,
    }
}

/// What `reader_test.go` says about the files of Go. A picture is compared by its
/// length only, because we did not take it.
fn of_go() -> Vec<Case> {
    const FOLDER: &str = "zip/go/testdata";
    let test = json!({"test.txt": "This is a test text file.\n"});
    let two = json!({"foo.txt": "foo\n", "bar.txt": "bar\n"});
    let tree = json!({
        "hello": "world \r\n", "dir/bar": "foo \r\n", "dir/empty/": "", "readonly": "important \r\n"
    });
    let large = json!({"README": "This small file is in ZIP64 format.\n"});
    let cases = upstream::files(FOLDER).into_iter().map(|file| {
        let mut bytes = upstream::bytes(&format!("{FOLDER}/{file}"));
        if file == "go-no-datadesc-sig.zip.base64" {
            bytes = from_base64(&bytes);
        }
        let right = match file.as_str() {
            "test.zip"
            | "test-prefix.zip"
            | "test-trailing-junk.zip"
            | "test-badbase.zip"
            | "test-baddirsz.zip" => with_picture(test.clone()),
            "symlink.zip" => Right::Json(json!({"symlink": "../target"})),
            "dd.zip" => Right::Json(json!({"filename": "This is a test textfile.\n"})),
            "winxp.zip" | "unix.zip" => Right::Json(tree.clone()),
            "crc32-not-streamed.zip"
            | "go-with-datadesc-sig.zip"
            | "go-no-datadesc-sig.zip.base64" => Right::Json(two.clone()),
            "zip64.zip" | "zip64-2.zip" => Right::Json(large.clone()),
            "comment-truncated.zip" | "dupdir.zip" => Right::Either,
            _ if file.starts_with("utf8-") => Right::Json(json!({"世界": ""})),
            "time-22738.zip" => Right::Json(json!({"file": ""})),
            _ if file.starts_with("time-") => Right::Json(json!({"test.txt": ""})),
            _ => Right::Taken,
        };
        Case::new(format!("go/{file}"), &[b"read", &bytes], right)
    });
    cases.collect()
}

fn with_picture(test: Value) -> Right {
    Right::Checked(Box::new(move |text| {
        let given: Value = serde_json::from_str(text).unwrap();
        let picture = given.get("gophercolor16x16.png").and_then(Value::as_str);
        let is_whole = picture.is_some_and(|picture| picture.len() == "bytes ".len() + 2 * 785);
        let is_right = is_whole && given.get("test.txt") == test.get("test.txt");
        (!is_right).then(|| "gives other files".to_owned())
    }))
}

fn from_base64(text: &[u8]) -> Vec<u8> {
    let letters: Vec<u8> = (b'A'..=b'Z')
        .chain(b'a'..=b'z')
        .chain(b'0'..=b'9')
        .collect();
    let value = |letter: &u8| match letter {
        b'+' => Some(62),
        b'/' => Some(63),
        _ => letters.iter().position(|other| other == letter),
    };
    let values: Vec<usize> = text.iter().filter_map(value).collect();
    let mut bytes = Vec::new();
    for part in values.chunks(4) {
        let held = part.iter().fold(0, |held, value| held << 6 | value) << (6 * (4 - part.len()));
        let three = u32::try_from(held).unwrap().to_be_bytes();
        bytes.extend(three.iter().skip(1).take(part.len() - 1));
    }
    bytes
}

#[test]
fn zip_files_in_native_programs() {
    report::check(&suite(), Target::Native);
}
