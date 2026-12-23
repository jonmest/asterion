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
    /// It has to be refused, or to give this text.
    RefusedOr(String),
    /// It has to give this value, written as `shared/values.ast` does.
    Json(Value),
    /// The function says what is wrong with the text. A refusal is wrong as well.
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
                let is_right = matches!(
                    self.right,
                    Right::Refused | Right::RefusedOr(_) | Right::Either
                );
                return (!is_right).then(|| format!("is refused: {}", short(message)));
            }
            Answer::Ok(text) => text,
        };
        match &self.right {
            Right::Refused => Some(format!("is taken, as {}", shown(text))),
            Right::Taken | Right::Either => None,
            Right::Text(right) | Right::RefusedOr(right) => different(text, right),
            Right::Json(right) => match serde_json::from_str(text) {
                Ok(given) => difference(&given, right, ""),
                Err(problem) => Some(format!("gives {}: {problem}", short(text))),
            },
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

/// The first place where a value of ours, whose numbers are objects with their text, is not the
/// right one. `place` is where in the whole the two are, such as `.items[2]`.
pub(crate) fn difference(given: &Value, right: &Value, place: &str) -> Option<String> {
    let is_same = match (given, right) {
        (Value::Object(given), Value::Number(right)) => {
            let text = given.get("#").and_then(Value::as_str);
            text.is_some_and(|text| same_number(text, &right.to_string()))
        }
        (Value::Array(given), Value::Array(right)) if given.len() == right.len() => {
            let mut pairs = given.iter().zip(right).enumerate();
            return pairs.find_map(|(index, (given, right))| {
                difference(given, right, &format!("{place}[{index}]"))
            });
        }
        (Value::Object(given), Value::Object(right)) if given.keys().eq(right.keys()) => {
            let mut fields = given.iter().zip(right.values());
            return fields.find_map(|((name, given), right)| {
                difference(given, right, &format!("{place}.{}", short(name)))
            });
        }
        (given, right) => given == right,
    };
    let at = if place.is_empty() {
        String::new()
    } else {
        format!("at {place} ")
    };
    let given = shown(&given.to_string());
    (!is_same).then(|| format!("{at}gives {given}, not {}", short(&right.to_string())))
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
    let problem = |right| difference(&given, &right, "");
    assert_eq!(problem(serde_json::json!({"a": [1, "x"]})), None);
    let wrong = Some("at .a[1] gives \"x\", not \"y\"".to_owned());
    assert_eq!(problem(serde_json::json!({"a": [1, "y"]})), wrong);
    assert!(problem(serde_json::json!({"a": [1]})).is_some());
}
