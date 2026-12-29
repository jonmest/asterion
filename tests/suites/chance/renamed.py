"""Names changed by chance as an editor does it: the program still compiles, and its tests say the same.

python3 renamed.py <asterion> <folder> <seed> <names for each file> <files...>
"""
import os
import random
import re
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.realpath(__file__))
asterion, folder, seed, names = sys.argv[1], os.path.realpath(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
files = sys.argv[5:]
source = open(os.path.join(HERE, "editor.py")).read()
exec(source[source.index("class Server:"):source.index("def change(text)")], globals().update(json=__import__("json"), queue=__import__("queue"), threading=__import__("threading")) or globals())
chance = random.Random(seed)


def offset(text, at):
    start = 0
    for _ in range(at["line"]):
        start = text.index("\n", start) + 1
    line = text[start:].split("\n", 1)[0].encode("utf-16-le")[: at["character"] * 2]
    return start + len(line.decode("utf-16-le"))


def outcome(file):
    done = subprocess.run([asterion, "test", file], cwd=os.path.dirname(file), capture_output=True, text=True, timeout=120)
    said = re.findall(r"^error.*", done.stdout + done.stderr, re.M)
    return done.returncode, re.findall(r"^\d+ of \d+ tests passed", done.stdout, re.M), said[:3]


wrong = refused = done = 0
for number, path in enumerate(files):
    root = os.path.join(folder, "renamed%d" % number)
    shutil.rmtree(root, ignore_errors=True)
    os.makedirs(root)
    file = os.path.join(root, os.path.basename(path))
    shutil.copy(path, file)
    uri = "file://" + file
    text = open(path, encoding="utf-8", newline="").read()
    before = outcome(file)
    server = Server(root)
    server.tell("textDocument/didOpen", {"textDocument": {"uri": uri, "languageId": "asterion", "version": 1, "text": text}})
    words = [found for found in re.finditer(r"[A-Za-z_][A-Za-z0-9_]*", text)]
    for found in chance.sample(words, min(names, len(words))):
        old = found.group()
        at = place(text, found.start())
        # A name that is free, or one that is somewhere in the file, which has to be refused or go well.
        new = chance.choice(["Zebra" if old[0].isupper() else "zebra", "Zebra" if old[0].isupper() else "zebra", chance.choice(words).group()])
        answer = server.ask("textDocument/rename", {"textDocument": {"uri": uri}, "position": at, "newName": new})
        edits = (answer.get("result") or {})
        edits = edits.get("changes", {}).get(uri) or [edit for one in edits.get("documentChanges", []) for edit in one.get("edits", []) if one["textDocument"]["uri"] == uri]
        if not edits:
            refused += 1
            continue
        done += 1
        changed = text
        for edit in sorted(edits, key=lambda edit: -offset(text, edit["range"]["start"])):
            changed = changed[:offset(text, edit["range"]["start"])] + edit["newText"] + changed[offset(text, edit["range"]["end"]):]
        open(file, "w", encoding="utf-8", newline="").write(changed)
        after = outcome(file)
        # A name that JSON or `Debug` writes is in a text of the test, which stays.
        texts = re.findall(r'"""(.*?)"""|"((?:[^"\\\n]|\\.)*)"', text, re.S)
        is_written = any(old in one or old in other for one, other in texts) and not after[2]
        if after != before and new != old and not is_written:
            wrong += 1
            print("   ", os.path.basename(path), at["line"] + 1, old, "->", new, before[:2], after)
            shutil.copy(file, file + ".%d" % wrong)
        shutil.copy(path, file)
    server.process.kill()
print(len(files), "files,", done, "renamed,", refused, "refused,", wrong, "wrong")
sys.exit(1 if wrong else 0)
