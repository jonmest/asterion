//! Arrays as the server sends them, and their text form.

use asterion_runtime_database::Value;

use super::types::Type;
use super::{decode, encode};

/// The most dimensions of an array.
const MOST_DIMENSIONS: i32 = 6;

/// The elements of an array with one dimension, or with none, as an empty one has. One with more
/// is the text that the server has for it.
pub(super) fn read(element: &Type, raw: &[u8]) -> Option<Value> {
    let (dimensions, rest) = number(raw)?;
    // Whether there are nulls, and the type of the elements.
    let (_, rest) = number(rest)?;
    let (_, mut rest) = number(rest)?;
    if !(0..=MOST_DIMENSIONS).contains(&dimensions) {
        return None;
    }
    let mut lengths = Vec::new();
    for _ in 0..dimensions {
        let (length, after) = number(rest)?;
        // The position of the first element.
        let (_, after) = number(after)?;
        lengths.push(usize::try_from(length).ok()?);
        rest = after;
    }
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (length, after) = number(rest)?;
        let Ok(length) = usize::try_from(length) else {
            // The length -1 stands for null.
            found.push(Value::Null);
            rest = after;
            continue;
        };
        let (content, after) = after.split_at_checked(length)?;
        found.push(decode::value(element, content)?);
        rest = after;
    }
    let count = lengths
        .iter()
        .try_fold(1_usize, |all, &length| all.checked_mul(length))?;
    match lengths.as_slice() {
        [] => found.is_empty().then_some(Value::Items(found)),
        _ if count != found.len() => None,
        [_] => Some(Value::Items(found)),
        [_, inner @ ..] => {
            let texts: Option<Vec<String>> = found
                .iter()
                .map(|value| encode::element(value, element))
                .collect();
            Some(Value::Text(grouped(texts?, inner)))
        }
    }
}

/// The elements of an array in its text form, such as `{a,NULL,"b,c"}`, as texts, or `None` if it has more than one
/// dimension or something else than a comma between them.
pub(super) fn from_text(text: &str) -> Option<Vec<Value>> {
    // The position of the first element stands before it if it is not 1, as in `[0:1]={a,b}`.
    let content = match text.strip_prefix('[') {
        Some(after) => after.split_once("]={")?.1,
        None => text.strip_prefix('{')?,
    };
    let mut rest = content.strip_suffix('}')?.chars().peekable();
    let mut found = Vec::new();
    if rest.peek().is_none() {
        return Some(found);
    }
    loop {
        let mut item = String::new();
        let is_quoted = rest.next_if_eq(&'"').is_some();
        while let Some(next) = rest.next_if(|&next| is_quoted || next != ',') {
            match next {
                '\\' => item.push(rest.next()?),
                '"' => break,
                '{' | '}' | ';' if !is_quoted => return None,
                other => item.push(other),
            }
        }
        found.push(if !is_quoted && item == "NULL" {
            Value::Null
        } else {
            Value::Text(item)
        });
        match rest.next() {
            None => return Some(found),
            Some(',') => {}
            Some(_) => return None,
        }
    }
}

/// The texts of the elements in brackets, as in `{{1,2},{3,4}}`: groups as long as the last of
/// `lengths` first.
fn grouped(mut texts: Vec<String>, lengths: &[usize]) -> String {
    for &length in lengths.iter().rev() {
        let groups = texts.chunks(length.max(1)).map(braces);
        texts = groups.collect();
    }
    braces(&texts)
}

/// `{a,b}`.
pub(super) fn braces(texts: &[String]) -> String {
    format!("{{{}}}", texts.join(","))
}

/// The first four bytes as a number, and the rest.
fn number(raw: &[u8]) -> Option<(i32, &[u8])> {
    let (first, rest) = raw.split_first_chunk::<4>()?;
    Some((i32::from_be_bytes(*first), rest))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_database::Value;

    use super::super::types::{Form, Type};
    use super::{from_text, read};

    fn bytes(numbers: &[i32]) -> Vec<u8> {
        let bytes = numbers.iter().flat_map(|number| number.to_be_bytes());
        bytes.collect()
    }

    // [PRG-28]
    #[test]
    fn an_array_has_its_elements_and_nulls() {
        let int4 = Arc::new(Type {
            name: "int4".into(),
            form: Form::Int4,
        });
        let found = read(&int4, &bytes(&[1, 1, 23, 3, 1, 4, 7, -1, 4, 8]));
        let expected = vec![Value::Whole(7), Value::Null, Value::Whole(8)];
        assert_eq!(found, Some(Value::Items(expected)));
        assert_eq!(
            read(&int4, &bytes(&[0, 0, 23])),
            Some(Value::Items(Vec::new()))
        );
        assert_eq!(int4.array().name, "int4[]");
        // Two rows with two columns.
        let square = bytes(&[2, 0, 23, 2, 1, 2, 1, 4, 1, 4, 2, 4, 3, -1]);
        assert_eq!(
            read(&int4, &square),
            Some(Value::Text("{{1,2},{3,NULL}}".into()))
        );
    }

    // [PRG-216]
    #[test]
    fn an_array_that_comes_as_text_has_its_elements() {
        let text = |text: &str| Value::Text(text.to_owned());
        assert_eq!(from_text("{}"), Some(Vec::new()));
        assert_eq!(
            from_text(r#"{10.0.0.1,NULL,"NULL","","a \"b\" \\, {c}"}"#),
            Some(vec![
                text("10.0.0.1"),
                Value::Null,
                text("NULL"),
                text(""),
                text(r#"a "b" \, {c}"#),
            ])
        );
        let shifted = Some(vec![text("a"), text("b")]);
        assert_eq!(from_text("[0:1]={a,b}"), shifted);
        // Two dimensions, a box, whose arrays have another sign, and what no server sends.
        for other in [
            "{{a},{b}}",
            "{(3,4),(1,2);(3,4),(1,2)}",
            "a",
            "{\"a",
            "{a",
            "{\"a\"b}",
            "[0:1]",
            "",
        ] {
            assert_eq!(from_text(other), None, "{other}");
        }
    }

    // [PRG-125]
    #[test]
    fn an_array_whose_lengths_are_wrong_is_not_read() {
        let int4 = Type {
            name: "int4".into(),
            form: Form::Int4,
        };
        for wrong in [
            &[2][..],
            &[1, 0, 23, i32::MAX, 1],
            &[1, 0, 23, 1, 1, i32::MAX],
            &[1, 0, 23, 2, 1, 4, 7],
            &[7, 0, 23],
            &[-1, 0, 23],
            &[2, 0, 23, i32::MAX, 1, i32::MAX, 1],
            &[2, 0, 23, 0, 1, 0, 1, 4, 7],
        ] {
            assert_eq!(read(&int4, &bytes(wrong)), None, "{wrong:?}");
        }
    }
}
