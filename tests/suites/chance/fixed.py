"""What the editor offers to fix an error: afterwards an error is gone, and nothing is written wrong that was not before.

python3 fixed.py <asterion> <folder> <seed> <mistakes for each file> <files...>
"""
import json
import os
import queue
import random
import re
import shutil
import subprocess
import sys
import threading

HERE = os.path.dirname(os.path.realpath(__file__))
asterion, folder, seed, mistakes = sys.argv[1], os.path.realpath(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
files = sys.argv[5:]
source = open(os.path.join(HERE, "editor.py")).read()
exec(source[source.index("class Server:"):source.index("def change(text)")])
source = open(os.path.join(HERE, "renamed.py")).read()
exec(source[source.index("def offset("):source.index("def outcome(")])
chance = random.Random(seed)
FOREIGN = {"len": "length", "push": "append", "print_line": "println", "to_upper": "toUpperCase", "i32": "int", "String": "string", "Bool": "boolean", "fn": "function", "match": "switch", "None": "null", "&&": "and", "||": "or", "contains": "includes", "map": "select", "first": "head", "concat": "extend", "!=": "<>", "unwrap_or": "or_else"}


def mistake(text):
    """The text with one mistake as people make them."""
    pick = chance.random()
    words = list(re.finditer(r"[A-Za-z_][A-Za-z0-9_]*|&&|\|\||!=", text))
    word = chance.choice(words)
    old = word.group()
    if pick < 0.3:
        known = [one for one in words if one.group() in FOREIGN] or [word]
        word = chance.choice(known)
        new = FOREIGN.get(word.group(), old + "s")
    elif pick < 0.5 and len(old) > 3:
        at = chance.randrange(1, len(old) - 1)
        new = old[:at] + old[at + 1] + old[at] + old[at + 2:]
    elif pick < 0.65:
        lines = [one for one in re.finditer(r"^import .*\n", text, re.M)]
        if lines:
            line = chance.choice(lines)
            return text[: line.start()] + text[line.end():]
        new = old + old
    elif pick < 0.85:
        signs = list(re.finditer(r"[(){}\[\],?:]|=>|->|\bdoes\b|\bmut\b|\bwith\b", text))
        sign = chance.choice(signs)
        return text[: sign.start()] + text[sign.end():]
    else:
        new = chance.choice(words).group()
    return text[: word.start()] + new + text[word.end():]


def wait(server, uri):
    # Every answer comes after what was said about the text before it.
    server.ask("textDocument/documentSymbol", {"textDocument": {"uri": uri}})
    return [one for one in server.said.get(uri, []) if one.get("severity") == 1]


wrong = fixes = 0
for number, path in enumerate(files):
    root = os.path.join(folder, "fixed%d" % number)
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    file = os.path.join(root, os.path.basename(path))
    shutil.copy(path, file)
    uri = "file://" + file
    right = open(path, encoding="utf-8", newline="").read()
    server = Server(root)
    version = 1
    server.tell("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "asterion", "version": version, "text": right}})

    def show(text):
        global version
        version += 1
        server.tell("textDocument/didChange", {"textDocument": {"uri": uri, "version": version}, "contentChanges": [{"text": text}]})
        return wait(server, uri)

    for _ in range(mistakes):
        text = mistake(right)
        errors = show(text)
        is_broken = any(str(one.get("code", "")).startswith(("GRM", "LEX")) for one in errors)
        # In code with a `)` too few, what stands behind a call is not where one sees it.
        for error in [] if is_broken else errors[:3]:
            answer = server.ask("textDocument/codeAction", {"textDocument": {"uri": uri}, "range": error["range"], "context": {"diagnostics": [error], "only": ["quickfix"]}})
            for action in (answer.get("result") or [])[:4]:
                edit = action.get("edit") or {}
                edits = edit.get("changes", {}).get(uri) or [one for many in edit.get("documentChanges", []) for one in many.get("edits", []) if many["textDocument"]["uri"] == uri]
                if not edits or all(one["message"] != error["message"] for one in action.get("diagnostics", [error])):
                    continue
                fixes += 1
                changed = text
                for one in sorted(edits, key=lambda one: -offset(text, one["range"]["start"])):
                    changed = changed[: offset(text, one["range"]["start"])] + one["newText"] + changed[offset(text, one["range"]["end"]):]
                after = show(changed)
                said = [[one["message"] for one in all_] for all_ in (errors, after)]
                # An offer is about one of the errors at this place, and does not say which.
                is_there = all(said[1].count(one) >= said[0].count(one) for one in said[0])
                syntax = [one for one in after if str(one.get("code", "")).startswith(("GRM", "LEX"))]
                was_syntax = [one for one in errors if str(one.get("code", "")).startswith(("GRM", "LEX"))]
                if is_there or len(syntax) > len(was_syntax):
                    wrong += 1
                    if wrong < 13:
                        line = error["range"]["start"]["line"]
                        print("   ", os.path.basename(path), line + 1, error.get("code"), error["message"].split("\n")[0][:170])
                        print("        code: ", text.split("\n")[line].strip()[:150])
                        print("        offer:", action["title"][:170], "|", [one["newText"] for one in edits][:2])
                        print("        after:", [one["message"].split("\n")[0][:130] for one in after][:2])
                show(text)
    server.process.kill()
print(len(files), "files,", fixes, "fixes,", wrong, "wrong")
sys.exit(1 if wrong else 0)
