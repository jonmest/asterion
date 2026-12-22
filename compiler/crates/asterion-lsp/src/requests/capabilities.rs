//! What the server can do, as its answer to `initialize` says.

use serde_json::{Value, json};

use crate::text::Encoding;

/// The capabilities of the server.
pub(crate) fn answer(encoding: Encoding) -> Value {
    let token_types = super::tokens::TYPES;
    json!({
        "capabilities": {
            "positionEncoding": encoding.name(),
            // The whole text with each change.
            "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
            "hoverProvider": true,
            "definitionProvider": true,
            "implementationProvider": true,
            "referencesProvider": true,
            "documentHighlightProvider": true,
            "inlayHintProvider": true,
            "foldingRangeProvider": true,
            "workspaceSymbolProvider": true,
            "semanticTokensProvider": {
                "legend": { "tokenTypes": token_types, "tokenModifiers": [] },
                "full": true,
            },
            "completionProvider": { "triggerCharacters": ["."] },
            "signatureHelpProvider": { "triggerCharacters": ["(", ","] },
            "documentSymbolProvider": true,
            "documentFormattingProvider": true,
            "codeActionProvider": true,
            "renameProvider": { "prepareProvider": true },
            "workspace": { "fileOperations": { "willRename": { "filters": [
                { "scheme": "file", "pattern": { "glob": "**/*.ast", "matches": "file" } },
                { "scheme": "file", "pattern": { "glob": "**", "matches": "folder" } },
            ] } } },
        },
        "serverInfo": { "name": "asterion", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// The request that asks the editor to say when files change on the disk, as after another branch is
/// checked out.
pub(crate) fn watch_files() -> Value {
    let watchers = ["**/*.ast", "**/asterion.toml", "**/asterion.lock"];
    let watchers = watchers.map(|pattern| json!({ "globPattern": pattern }));
    json!({ "registrations": [{
        "id": "files",
        "method": "workspace/didChangeWatchedFiles",
        "registerOptions": { "watchers": watchers },
    }] })
}
