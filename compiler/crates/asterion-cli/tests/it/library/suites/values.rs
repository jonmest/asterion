//! Values for programs that write a format, as `shared/values.ast` reads them.

use serde_json::Value;

use super::program;

/// A value as words with a space between them.
pub(crate) fn words(value: &Value) -> String {
    let mut words = Vec::new();
    add(value, &mut words);
    words.join(" ")
}

fn add(value: &Value, words: &mut Vec<String>) {
    match value {
        Value::Null | Value::Bool(_) => words.push(value.to_string()),
        Value::Number(number) => words.push(format!("#{number}")),
        Value::String(text) => words.push(text_word(text)),
        Value::Array(items) => {
            words.push(format!("[{}", items.len()));
            for item in items {
                add(item, words);
            }
        }
        Value::Object(fields) => {
            words.push(format!("{{{}", fields.len()));
            for (name, field) in fields {
                words.push(text_word(name));
                add(field, words);
            }
        }
    }
}

fn text_word(text: &str) -> String {
    format!("\"{}", program::hex(text.as_bytes()))
}

#[test]
fn a_value_becomes_words() {
    let value = serde_json::json!({"a": [1, true, null, ""]});
    assert_eq!(words(&value), "{1 \"61 [4 #1 true null \"-");
}
