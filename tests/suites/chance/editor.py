"""Changes by chance in an editor: after them the language server says about a file what it says about the same text
opened anew, and it answers every question at every place without an error.

python3 editor.py <asterion> <folder> <seed> <changes> <files...>
"""
import json
import os
import queue
import random
import shutil
import subprocess
import sys
import threading

asterion, folder, seed, changes = sys.argv[1], os.path.realpath(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
chance = random.Random(seed)
PIECES = ["", "", "", " ", "\n", "(", ")", "{", "}", "[", "]", "\"", "\"\"\"", "${", ",", ".", "?", "|", "=>", "->", "= ", "fn ", "let ", "match ", "if ", "type ", "does ", "with ", "effect ", "trait ", "impl ", "test \"a\" {\n}\n", "handle ", "\U0001f600", "\u00e4", "\r\n", "\t", "0", "1.5e", "'", "// ", "/// ", "import std/time with Clock\n", "x", "Self", "\u0000", "\\", "`", "<", "&&"]
ASKED = ["hover", "completion", "definition", "references", "documentHighlight", "signatureHelp", "prepareRename", "typeDefinition", "implementation"]


class Server:
    def __init__(self, root):
        self.process = subprocess.Popen([asterion, "lsp"], cwd=root, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.answers, self.said, self.count = queue.Queue(), {}, 0
        threading.Thread(target=self.listen, daemon=True).start()
        self.errors = []
        threading.Thread(target=lambda: self.errors.extend(self.process.stderr), daemon=True).start()
        self.can = self.ask("initialize", {"processId": None, "rootUri": "file://" + root, "capabilities": {"textDocument": {"publishDiagnostics": {}}}})["result"]["capabilities"]
        self.tell("initialized", {})

    def listen(self):
        while True:
            length = 0
            while (line := self.process.stdout.readline()) not in (b"\r\n", b""):
                if line.lower().startswith(b"content-length:"):
                    length = int(line.split(b":")[1])
            if not length:
                self.answers.put(None)
                return
            message = json.loads(self.process.stdout.read(length))
            if message.get("method") == "textDocument/publishDiagnostics":
                self.said[message["params"]["uri"]] = message["params"]["diagnostics"]
            elif "method" in message and "id" in message:
                self.send({"id": message["id"], "result": None})
            elif "id" in message:
                self.answers.put(message)

    def send(self, message):
        data = json.dumps({"jsonrpc": "2.0", **message}).encode()
        self.process.stdin.write(b"Content-Length: %d\r\n\r\n" % len(data) + data)
        self.process.stdin.flush()

    def tell(self, method, params):
        self.send({"method": method, "params": params})

    def ask(self, method, params):
        self.count += 1
        self.send({"id": self.count, "method": method, "params": params})
        answer = self.answers.get(timeout=60)
        if answer is None:
            raise RuntimeError("the server ended: " + b"".join(self.errors[-20:]).decode())
        return answer


def place(text, at):
    before = text[:at]
    line = before.count("\n")
    start = before.rfind("\n") + 1
    return {"line": line, "character": len(before[start:].encode("utf-16-le")) // 2}


def change(text):
    """Where a change begins and ends, and the new text there."""
    at = chance.randint(0, len(text))
    pick = chance.random()
    if pick < 0.5:
        end = min(len(text), at + chance.choice([0, 0, 0, 1, 1, 2, 5]))
        return at, end, chance.choice(PIECES)
    if pick < 0.7:
        end = min(len(text), at + chance.randint(0, 60))
        return at, end, ""
    other = chance.randint(0, len(text))
    return at, at, text[other:other + chance.randint(1, 80)]


def between(text, at):
    """No place in the middle of a line end."""
    return at - 1 if 0 < at < len(text) and text[at - 1:at + 1] == "\r\n" else at


def views(server, uri):
    about = {"textDocument": {"uri": uri}}
    found = {"diagnostics": server.ask("textDocument/diagnostic", about)} if "diagnosticProvider" in server.can else {}
    for name in ("documentSymbol", "foldingRange", "semanticTokens/full", "formatting"):
        provider = {"documentSymbol": "documentSymbolProvider", "foldingRange": "foldingRangeProvider", "semanticTokens/full": "semanticTokensProvider", "formatting": "documentFormattingProvider"}[name]
        if provider in server.can:
            found[name] = server.ask("textDocument/" + name, {**about, "options": {"tabSize": 2, "insertSpaces": True}})
    found["said"] = {"result": server.said.get(uri) or []}
    for answer in found.values():
        answer.pop("id", None)
        if isinstance(answer.get("result"), dict):
            answer["result"].pop("resultId", None)
    return found


wrong = 0
for number, path in enumerate(sys.argv[5:]):
    root = os.path.join(folder, "editor%d" % number)
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    file = os.path.join(root, os.path.basename(path))
    shutil.copy(path, file)
    uri = "file://" + file
    text = open(path, encoding="utf-8", newline="").read()
    server, original, history = Server(root), text, []
    server.tell("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "asterion", "version": 1, "text": text}})
    for version in range(2, changes + 2):
        if chance.random() < 0.02:
            text = original
            server.tell("textDocument/didChange", {"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]})
        else:
            at, end, new = change(text)
            at, end = between(text, at), between(text, end)
            edit = {"range": {"start": place(text, at), "end": place(text, max(at, end))}, "text": new}
            text = text[:at] + new + text[max(at, end):]
            server.tell("textDocument/didChange", {"textDocument": {"uri": uri, "version": version}, "contentChanges": [edit]})
        history.append(text)
        for _ in range(3):
            what = chance.choice(ASKED)
            asked = {"textDocument": {"uri": uri}, "position": place(text, between(text, chance.randint(0, len(text)))), "context": {"includeDeclaration": True, "triggerKind": 1}}
            answer = server.ask("textDocument/" + what, asked)
            if "error" in answer and answer["error"]["code"] not in (-32601, -32602, -32803, -32801):
                print("   ", os.path.basename(path), version, what, asked["position"], str(answer["error"])[:300])
                open(os.path.join(root, "text%d.ast" % version), "w", encoding="utf-8", newline="").write(text)
                wrong += 1
        if version % 10 == 0:
            fresh = Server(root)
            fresh.tell("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "asterion", "version": 1, "text": text}})
            one, two = views(server, uri), views(fresh, uri)
            fresh.process.kill()
            for name in one:
                if one[name] != two[name]:
                    print("   ", os.path.basename(path), version, name, "is not what it is for the same text opened anew")
                    print("       ", str(one[name])[:300])
                    print("       ", str(two[name])[:300])
                    open(os.path.join(root, "text%d.ast" % version), "w", encoding="utf-8", newline="").write(text)
                    wrong += 1
        if wrong > 5:
            break
    server.process.kill()
    if wrong > 5:
        break
print(len(sys.argv[5:]), "files with", changes, "changes each,", wrong, "wrong")
sys.exit(1 if wrong else 0)
