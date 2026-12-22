//! Starting and ending a session, and messages that the server cannot use.

use asterion_lsp::Ending;
use serde_json::{Value, json};

use crate::memory::{self, Memory};

// [PKG-24]
#[test]
fn a_session_starts_and_ends_as_the_protocol_says() {
    let mut host = Memory::new(&[]);
    let mut messages = vec![
        memory::initialize(&["utf-16", "utf-8"]),
        memory::notification("initialized", &json!({})),
    ];
    messages.extend(memory::shutdown_and_exit(1));
    let (answers, ending) = memory::session(&mut host, &messages);
    assert_eq!(ending, Ending::Asked);
    let capabilities = &memory::answer(&answers, 0)["result"]["capabilities"];
    assert_eq!(capabilities["positionEncoding"], "utf-8");
    assert_eq!(capabilities["textDocumentSync"]["change"], 1);
    assert_eq!(capabilities["hoverProvider"], true);
    assert_eq!(
        capabilities["completionProvider"],
        json!({ "triggerCharacters": ["."] })
    );
    assert_eq!(memory::answer(&answers, 1)["result"], Value::Null);
}

// [PKG-24]
#[test]
fn an_editor_that_watches_files_is_asked_to_and_a_change_is_looked_at() {
    let watches =
        json!({ "workspace": { "didChangeWatchedFiles": { "dynamicRegistration": true } } });
    let first = memory::request(0, "initialize", &json!({ "capabilities": watches }));
    let text = "fn main() -> Unit {}\n";
    let changed = |path| {
        let changes = json!({ "changes": [{ "uri": memory::uri(path), "type": 2 }] });
        memory::notification("workspace/didChangeWatchedFiles", &changes)
    };
    let look = |id| memory::at(id, "textDocument/hover", "src/main.ast", 0, 0);
    for (path, reads) in [("src/main.ast", 1), ("src/other.ast", 2)] {
        let mut host = Memory::new(&[("src/main.ast", text)]);
        let messages = [
            first.clone(),
            memory::notification("initialized", &json!({})),
            memory::open("src/main.ast", text),
            look(1),
            // The text of an open file is that in the editor.
            changed(path),
            look(2),
        ];
        let (answers, _) = memory::session(&mut host, &messages);
        let mut asked = answers.iter().map(|message| &message["method"]);
        assert!(asked.any(|method| method == "client/registerCapability"));
        assert_eq!(host.reads, reads, "{path}");
    }
}

// [PKG-24]
#[test]
fn utf_16_is_used_unless_utf_8_is_offered() {
    let mut host = Memory::new(&[]);
    let (answers, _) = memory::session(&mut host, &[memory::initialize(&[])]);
    let capabilities = &memory::answer(&answers, 0)["result"]["capabilities"];
    assert_eq!(capabilities["positionEncoding"], "utf-16");
}

// [PKG-24]
#[test]
fn an_exit_without_shutdown_or_the_end_of_the_input_is_abrupt() {
    let mut host = Memory::new(&[]);
    let exit = json!({ "jsonrpc": "2.0", "method": "exit" });
    let (_, ending) = memory::session(&mut host, &[memory::initialize(&[]), exit]);
    assert_eq!(ending, Ending::Abrupt);
    let (_, ending) = memory::session(&mut host, &[memory::initialize(&[])]);
    assert_eq!(ending, Ending::Abrupt);
}

// [PKG-24]
#[test]
fn wrong_messages_get_errors_and_the_session_goes_on() {
    let mut host = Memory::new(&[]);
    let hover = memory::at(3, "textDocument/hover", "src/main.ast", 0, 0);
    let mut messages = vec![
        hover,
        memory::initialize(&[]),
        memory::request(4, "textDocument/unknown", &json!({})),
        memory::request(
            5,
            "textDocument/hover",
            &json!({ "position": { "line": -1 } }),
        ),
        json!({ "jsonrpc": "2.0", "id": 6 }),
        memory::at(10, "textDocument/hover", "src/main.ast", 0, 0),
        // Positions far outside the text.
        memory::at(
            7,
            "textDocument/definition",
            "src/missing.ast",
            99999,
            99999,
        ),
    ];
    messages.extend(memory::shutdown_and_exit(8));
    messages.push(memory::request(9, "shutdown", &Value::Null));
    let (answers, ending) = memory::session(&mut host, &messages);
    let code = |id| memory::answer(&answers, id)["error"]["code"].clone();
    // Before `initialize`.
    assert_eq!(answers[0]["error"]["code"], -32002);
    assert_eq!(code(4), -32601);
    assert_eq!(code(5), -32602);
    assert_eq!(code(6), -32600);
    // A document that is not open.
    assert_eq!(memory::answer(&answers, 10)["result"], Value::Null);
    assert_eq!(memory::answer(&answers, 7)["result"], Value::Null);
    assert_eq!(ending, Ending::Asked);
}

// [PKG-24]
#[test]
fn text_that_is_not_json_is_answered_without_a_number() {
    let mut input = Vec::new();
    for body in ["{\"jsonrpc\":", "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}"] {
        input.extend(format!("Content-Length: {}\r\n\r\n{body}", body.len()).into_bytes());
    }
    let mut output = Vec::new();
    let library = asterion_compile::Library::new();
    let ending = asterion_lsp::serve(
        input.as_slice(),
        &mut output,
        &mut Memory::new(&[]),
        &library,
    );
    assert_eq!(ending.unwrap(), Ending::Abrupt);
    let output = String::from_utf8(output).unwrap();
    assert!(output.contains(r#""id":null"#), "{output}");
    assert!(output.contains("-32700"), "{output}");
}
