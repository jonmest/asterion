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
        },
        "serverInfo": { "name": "asterion", "version": env!("CARGO_PKG_VERSION") },
    })
}
