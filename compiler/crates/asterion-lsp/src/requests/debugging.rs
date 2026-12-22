//! The answer to an editor that wants to debug a program when there is nothing to debug, as when the
//! program has a mistake (PRG-76). The Debug Adapter Protocol frames its messages as that of the
//! language server does. When there is a program, the debugger answers itself.

use std::io::{self, Read, Write};

use serde_json::{Value, json};

use crate::wire::{self, Frame, Reader};

/// Answers the first request of an editor with a problem, which it shows to the person.
///
/// # Errors
/// If a stream fails.
pub fn refuse(input: impl Read, output: &mut impl Write, problem: &str) -> io::Result<()> {
    let Frame::Message(request) = Reader::new(input).next()? else {
        return Ok(());
    };
    let request: Value = serde_json::from_slice(&request).unwrap_or_default();
    let of_request = |name: &str| request.get(name).cloned().unwrap_or_default();
    let problem = problem.trim_end();
    let answer = json!({
        "seq": 1,
        "type": "response",
        "request_seq": of_request("seq"),
        "command": of_request("command"),
        "success": false,
        "message": problem,
        "body": {"error": {"id": 1, "format": problem, "showUser": true}},
    });
    wire::write(output, &answer.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::refuse;
    use crate::wire::{self, Frame, Reader};

    // [PRG-76]
    #[test]
    fn an_editor_gets_the_problem_as_the_answer_to_its_first_request() {
        let mut input = Vec::new();
        wire::write(&mut input, r#"{"seq": 7, "command": "initialize"}"#).unwrap();
        let mut output = Vec::new();
        refuse(input.as_slice(), &mut output, "error: no\n").unwrap();
        let Frame::Message(answer) = Reader::new(output.as_slice()).next().unwrap() else {
            panic!("no answer")
        };
        let answer: Value = serde_json::from_slice(&answer).unwrap();
        assert_eq!(answer["request_seq"], 7);
        assert_eq!(answer["command"], "initialize");
        assert_eq!(answer["success"], false);
        assert_eq!(answer["body"]["error"]["format"], "error: no");
    }
}
