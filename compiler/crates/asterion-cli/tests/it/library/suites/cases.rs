//! What a case of a suite is, and whether an answer is right.

use serde_json::Value;

/// What a list says of a case that never gets an answer.
pub(crate) const HANGS: &str = "does not end";

/// One case. The program of the format gets its fields, of which the first says what to do.
pub(crate) struct Case {
    /// The name in the suite, without ` -- `.
    pub(crate) name: String,
    pub(crate) fields: Vec<Vec<u8>>,
    pub(crate) right: Right,
}

/// What is right for a case.
pub(crate) enum Right {
    /// It has to be refused.
    Refused,
    /// It has to be taken. What comes out is not in the suite.
    Taken,
    /// The suite leaves it open. Only a crash and an endless loop are wrong.
    Either,
    /// It has to give this text.
    Text(String),
    /// It has to give this value, written as `shared/values.ast` does.
    Json(Value),
    /// The function says what is wrong with the text.
    Checked(Check),
}

/// Says what is wrong with a text, if anything.
pub(crate) type Check = Box<dyn Fn(&str) -> Option<String>>;

/// What the program did with a case.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Ok(String),
    Refused(String),
    /// The program ended, with the first line of what it wrote to its error output.
    Crashed(String),
    /// No answer came in time.
    Hung,
}

impl Case {
    pub(crate) fn new(name: impl Into<String>, fields: &[&[u8]], right: Right) -> Self {
        Self {
            name: name.into(),
            fields: fields.iter().map(|field| field.to_vec()).collect(),
            right,
        }
    }

    /// What is wrong with an answer, in a few words, if anything.
    pub(crate) fn problem(&self, answer: &Answer) -> Option<String> {
        let text = match answer {
            Answer::Crashed(message) => return Some(format!("crashes: {}", short(message))),
            Answer::Hung => return Some(HANGS.to_owned()),
            Answer::Refused(message) => {
                let is_right = matches!(self.right, Right::Refused | Right::Either);
                return (!is_right).then(|| format!("is refused: {}", short(message)));
            }
            Answer::Ok(text) => text,
        };
        match &self.right {
            Right::Refused => Some(format!("is taken, as {}", shown(text))),
            Right::Taken | Right::Either => None,
            Right::Text(right) => different(text, right),
            Right::Json(right) => {
                let is_same =
                    serde_json::from_str(text).is_ok_and(|given| same_value(&given, right));
                (!is_same)
                    .then(|| format!("gives {}, not {}", shown(text), shown(&right.to_string())))
            }
            Right::Checked(check) => check(text),
        }
    }
}

/// What is wrong with a text that should be `right`.
pub(crate) fn different(text: &str, right: &str) -> Option<String> {
    (text != right).then(|| format!("gives {}, not {}", short(text), short(right)))
}

/// The start of a text on one line, for a list.
pub(crate) fn short(text: &str) -> String {
    const MOST: usize = 90;
    let characters = text.chars().map(|character| match character {
        '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{a0}' | '\u{2028}' | '\u{2029}' | '\u{feff}' => {
            character.escape_debug().to_string()
        }
        other => other.to_string(),
    });
    let line: String = characters.collect();
    if line.chars().count() <= MOST {
        return line;
    }
    let start: String = line.chars().take(MOST).collect();
    format!("{start}..")
}

/// The start of a value of ours, with its numbers as numbers.
fn shown(text: &str) -> String {
    let parts: Vec<&str> = text.split("{\"#\":\"").collect();
    let numbers = parts.iter().enumerate().map(|(index, part)| {
        if index == 0 {
            (*part).to_owned()
        } else {
            part.replacen("\"}", "", 1)
        }
    });
    short(&numbers.collect::<String>())
}

/// Whether a value of ours, whose numbers are objects with their text, is the right one.
fn same_value(given: &Value, right: &Value) -> bool {
    match (given, right) {
        (Value::Object(given), Value::Number(right)) => {
            let text = given.get("#").and_then(Value::as_str);
            text.is_some_and(|text| same_number(text, &right.to_string()))
        }
        (Value::Array(given), Value::Array(right)) => {
            given.len() == right.len()
                && (given.iter().zip(right)).all(|(given, right)| same_value(given, right))
        }
        (Value::Object(given), Value::Object(right)) => {
            given.len() == right.len()
                && (given.iter()).all(|(name, given)| {
                    right
                        .get(name)
                        .is_some_and(|right| same_value(given, right))
                })
        }
        (given, right) => given == right,
    }
}

/// Whether two texts are the same number: digit for digit if both are whole numbers, and as an
/// `f64` otherwise.
pub(crate) fn same_number(given: &str, right: &str) -> bool {
    let whole = |text: &str| text.strip_suffix(".0").unwrap_or(text).parse::<i128>();
    match (whole(given), whole(right)) {
        (Ok(given), Ok(right)) => given == right,
        _ => given
            .parse::<f64>()
            .is_ok_and(|given| right.parse() == Ok(given)),
    }
}

#[test]
fn numbers_are_compared_by_what_they_are() {
    assert!(same_number("8080.0", "8080") && same_number("1e3", "1000.0"));
    assert!(!same_number("9007199254740992", "9007199254740993"));
    let given = serde_json::json!({"a": [{"#": "1.0"}, "x"]});
    assert!(same_value(&given, &serde_json::json!({"a": [1, "x"]})));
    assert!(!same_value(&given, &serde_json::json!({"a": [1, "y"]})));
    assert!(!same_value(&given, &serde_json::json!({"a": [1]})));
}
