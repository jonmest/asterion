"""Compares the library with other programs on values by chance, and shows the smallest differences.

python3 compare.py yaml|toml|csv|json [count] [seed]    after the tests of the suite have run once
python3 compare.py store                                writes yaml/python.json for the tests

Reading: another program writes a value, and ours reads it. Writing: the other way round. The other
programs are PyYAML, `toml` and `tomllib`, and `csv` and `json` of Python.
"""

import csv
import io
import json
import pathlib
import random
import subprocess
import sys

here = pathlib.Path(__file__).resolve().parent
built = here.parent.parent / "compiler/target/tmp"
WORDS = ["", "a", "tea", "no", "Yes", "null", "~", "8080", "0x1F", "1.5", "012", "1_000", ".5",
         "2026-12-22", "12:30", "a: b", "a:b", "- a", "#a", "a #b", "it's", '"a"', "a\nb", "a\n", "\na",
         "a\n\nb\n", " a", "a ", "\ta", "a\tb", "é日本", "😀", "a\\b", "{a}", "[a", "a,b", "&a", "*a", "!a",
         "%a", "@a", "`a", "|", ">", "?", "? a", "-", "--- a", "...", "=", "<<", "a" * 90, "word " * 30,
         "\u0085", "\u2028", "\x07", "\x7f", "\ufeff", "a\r\nb", "true", "off", ":", ": a", "a:", "'", '"']


def text(chance):
    if chance.random() < 0.8:
        return chance.choice(WORDS)
    return "".join(chance.choice("ab :#-'\"\n\\,[]{}é\t") for _ in range(chance.randint(0, 12)))


def value(chance, depth, form):
    kind = chance.randint(0, 9)
    if depth == 0 or kind < 6:
        scalars = [lambda: text(chance), lambda: chance.randint(-(2**31), 2**31),
                   lambda: chance.choice([0.5, -1.25, 0.1, 1234.5]), lambda: chance.random() < 0.5]
        if form != "toml":
            scalars.append(lambda: None)
        return chance.choice(scalars)()
    if kind < 8:
        return [value(chance, depth - 1, form) for _ in range(chance.randint(0, 3))]
    # A name `#` is what an answer has in place of a number.
    names = [name if name != "#" else "##" for name in (text(chance) for _ in range(chance.randint(0, 3)))]
    return {name: value(chance, depth - 1, form) for name in names}


def words(item):
    """A value as `shared/values.ast` reads it."""
    digits = lambda text: '"' + (text.encode().hex() or "-")
    if item is None or isinstance(item, bool):
        return json.dumps(item)
    if isinstance(item, (int, float)):
        return f"#{item!r}".replace("e+", "e")
    if isinstance(item, str):
        return digits(item)
    if isinstance(item, list):
        return " ".join([f"[{len(item)}"] + [words(one) for one in item])
    return " ".join([f"{{{len(item)}"] + [f"{digits(name)} {words(one)}" for name, one in item.items()])


def ours(form, cases):
    """The answers of our program: a text, or None for a refusal, "crash", or "hangs"."""
    program, answers = built / f"suite_{form}_native/dist/main", []
    line = lambda fields: " ".join(field.encode().hex() or "-" for field in fields) + "\n"
    while len(answers) < len(cases):
        left = "".join(line(fields) for fields in cases[len(answers):])
        try:
            out, end = subprocess.run([program], input=left.encode(), capture_output=True, timeout=8).stdout, "crash"
        except subprocess.TimeoutExpired as problem:
            out, end = problem.stdout or b"", "hangs"
        for answer in out.decode().split("\n")[:-1]:
            content = answer[3:].replace("\\\\", "\0").replace("\\n", "\n").replace("\\r", "\r").replace("\0", "\\")
            answers.append(content if answer.startswith("ok ") else None)
        if len(answers) < len(cases):
            answers.append(end)
    return answers


def plain(item):
    """An answer of ours with its numbers as numbers."""
    if isinstance(item, dict):
        return float(item["#"]) if set(item) == {"#"} else {name: plain(one) for name, one in item.items()}
    return [plain(one) for one in item] if isinstance(item, list) else item


def tools(form):
    """How the other program writes and reads."""
    if form == "yaml":
        import yaml

        def write(item, chance):
            return yaml.safe_dump(item, allow_unicode=chance.random() < 0.7, width=chance.choice([20, 80]),
                                  default_flow_style=chance.choice([None, True, False]), sort_keys=False,
                                  indent=chance.choice([2, 4]), explicit_start=chance.random() < 0.2)
        return write, yaml.safe_load
    if form == "toml":
        import toml
        import tomllib

        def write(item, chance):
            try:
                return toml.dumps(item)
            except Exception:  # Mistakes of `toml` with some values.
                return "="
        return write, tomllib.loads
    if form == "json":
        return lambda item, chance: json.dumps(item, indent=chance.choice([None, 2]), ensure_ascii=chance.random() < 0.5), json.loads

    def write(item, chance):
        out = io.StringIO()
        csv.writer(out, quoting=chance.choice([csv.QUOTE_MINIMAL, csv.QUOTE_ALL])).writerows(item)
        return out.getvalue()
    return write, lambda content: list(csv.reader(io.StringIO(content, newline=""), strict=True))


def made(form, chance, count):
    if form == "csv":
        return [[[text(chance) for _ in range(width)] for _ in range(chance.randint(0, 4))]
                for width in (chance.randint(1, 4) for _ in range(count))]
    items = [value(chance, 3, form) for _ in range(count)]
    return [item if isinstance(item, dict) else {"a": item} for item in items] if form == "toml" else items


def compare(form, count, seed):
    chance = random.Random(seed)
    items = made(form, chance, count)
    write, read = tools(form)
    written = [write(item, chance) for item in items]
    operation = "read rows" if form == "csv" else "read"
    reading, writing = [], []
    for item, content, answer in zip(items, written, ours(form, [[operation, content] for content in written])):
        try:
            right = read(content)
        except Exception:
            continue
        if answer in (None, "crash", "hangs") or plain(json.loads(answer)) != right:
            reading.append((content, right, answer))
    for item, content in zip(items, ours(form, [["write", words(item)] for item in items])):
        content = json.loads(content) if form == "csv" and content not in (None, "crash", "hangs") else content
        try:
            given = read(content)
        except Exception as problem:
            given = f"refused: {str(problem).splitlines()[0]}"
        if given != item:
            writing.append((item, given, content))
    for what, found in ("reading", reading), ("writing", writing):
        print(f"{form}, {what}: {len(found)} of {count} differ")
        seen = set()
        for parts in sorted(found, key=lambda parts: len(repr(parts[0])))[:200]:
            # Of those with the same answer, one is enough.
            if repr(parts[2])[:20] in seen or len(seen) > 14:
                continue
            seen.add(repr(parts[2])[:20])
            print("  given", repr(parts[0])[:150], "\n    right", repr(parts[1])[:150], "\n    ours ", repr(parts[2])[:150])


def store():
    chance = random.Random(23)
    write, read = tools("yaml")
    cases, seen = [], set()
    for item in made("yaml", chance, 400):
        content = write(item, chance)
        # PyYAML takes these two for line ends, as YAML 1.1 did.
        is_open = "\x85" in content or "\u2028" in content
        if content not in seen and not is_open and len(content) < 400 and read(content) == item:
            seen.add(content)
            cases.append({"yaml": content, "json": item})
    lines = ",\n".join(json.dumps(case) for case in cases)
    (here / "yaml/python.json").write_text(f"[\n{lines}\n]\n")


if sys.argv[1] == "store":
    store()
else:
    _, form, count, seed, *_ = sys.argv + ["2000", "1"][len(sys.argv) - 2:]
    compare(form, int(count), int(seed))
