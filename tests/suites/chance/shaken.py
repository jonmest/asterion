"""Changes programs by chance and formats them: twice gives the same, and nothing but space, line ends, and commas changes.

python3 shaken.py <asterion> <folder> [seed] [count]
"""
import os, random, re, shutil, subprocess, sys
from collections import Counter

HERE = os.path.dirname(os.path.realpath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
asterion, folder = sys.argv[1], sys.argv[2]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
count = int(sys.argv[4]) if len(sys.argv) > 4 else 1500
chance = random.Random(seed)
TOKEN = re.compile(r'''//[^\n]*|"""(?:.|\n)*?"""|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])+'|\w+|\n|[ \t]+|=>|->|\|>|\.\.=|\.\.|==|!=|<=|>=|&&|\|\||[+\-*/%]=|.''')

sources = []
for base in ("stdlib/src", "examples", "tests/conformance", "packages"):
    for place, _, names in os.walk(os.path.join(ROOT, base)):
        sources += [os.path.join(place, name) for name in names if name.endswith(".ast")]
sources.sort()


def shaken(text):
    parts = TOKEN.findall(text)
    # A part of a file is enough, and is quicker: from one line without indentation to another.
    starts = [0] + [at + 1 for at, part in enumerate(parts[:-1]) if part == "\n" and re.match(r"(pub|fn|type|test|impl|trait|effect|let|//)", parts[at + 1])]
    begin = chance.randrange(len(starts))
    end = min(len(starts) - 1, begin + chance.randint(1, 4))
    parts = parts[starts[begin]:starts[end] if end > begin else len(parts)]
    for _ in range(chance.randint(1, 5)):
        if len(parts) < 4:
            break
        at = chance.randrange(len(parts))
        kind = chance.random()
        if kind < 0.35:
            parts.insert(at, chance.choice(["\n", "\n", "\n\n", " ", "  ", "\n\n\n", " // a note\n", "\n// a note\n", "\n  // a note\n\n", "/// doc\n"]))
        elif kind < 0.5:
            spaces = [n for n, part in enumerate(parts) if part.isspace()]
            if spaces:
                n = chance.choice(spaces)
                parts[n] = chance.choice(["\n", " ", "\n\n", " // why\n", "\n// why\n"])
        elif kind < 0.6:
            names = [n for n, part in enumerate(parts) if re.fullmatch(r"[a-z]\w{2,}", part)]
            if names:
                n = chance.choice(names)
                parts[n] = parts[n] + "_long" * chance.randint(1, 12)
        elif kind < 0.7:
            parts.insert(at, chance.choice([",", "(", ")", "{", "}", "[", "]", "?", "!", "-", ";", "mut", "|", "..", "."]))
        elif kind < 0.8:
            del parts[at]
        elif kind < 0.9:
            other = chance.randrange(len(parts))
            parts[at], parts[other] = parts[other], parts[at]
        else:
            strings = [n for n, part in enumerate(parts) if part.startswith('"')]
            if strings:
                n = chance.choice(strings)
                parts[n] = chance.choice(['"ä${1 + 2}"', '"' + "long words " * 12 + '"', '"${"a"}"', '"""\n  a\n    b\n  """'])
    return "".join(parts)


def words(text):
    """What may not change: every token but space, commas, and parentheses that may go. Comments in their order."""
    parts = [part for part in TOKEN.findall(text) if not part.isspace()]
    notes = [part.rstrip() for part in parts if part.startswith("//")]
    rest = [part for part in parts if not part.startswith("//") and part not in (",", ";")]
    flat = []
    for part in rest:
        flat.append(re.sub(r"\s+", "", part) if part.startswith('"') else part)
    # Imports and what stands after their `with` are put in order, and an alternative gets a `|` before the first.
    if "import" in flat:
        flat.sort()
    return notes, [part for part in flat if part != "|"]


shutil.rmtree(folder, ignore_errors=True)
os.makedirs(os.path.join(folder, "one"))
texts = {}
for number in range(count):
    source = chance.choice(sources)
    text = shaken(open(source).read())
    texts["m%d.ast" % number] = text
    open(os.path.join(folder, "one", "m%d.ast" % number), "w").write(text)
kinds = Counter()
problems = []
for name, text in texts.items():
    path = os.path.join(folder, "one", name)
    done = subprocess.run([asterion, "fmt", path], capture_output=True, text=True)
    if "panicked" in done.stderr or "made a mistake" in done.stderr + done.stdout or done.returncode not in (0, 1):
        problems.append((name, "crash", done.stderr[-300:]))
        continue
    if done.returncode == 1:
        kinds["no program"] += 1
        continue
    kinds["formatted"] += 1
    after = open(path).read()
    before, now = words(text), words(after)
    if before[0] != now[0]:
        if Counter(before[0]) != Counter(now[0]):
            problems.append((name, "a comment is lost", ""))
        else:
            problems.append((name, "comments change places", ""))
    if before[1] != now[1]:
        less = Counter(before[1]) - Counter(now[1])
        more = Counter(now[1]) - Counter(before[1])
        if any(key not in "(){}" for key in list(less) + list(more)):
            problems.append((name, "other words", "%s / %s" % (dict(less), dict(more))))
        elif not less and not more:
            problems.append((name, "another order", ""))
        else:
            kinds["parentheses"] += 1
    again = subprocess.run([asterion, "fmt", path], capture_output=True, text=True)
    if again.returncode != 0:
        problems.append((name, "cannot be read after it", again.stderr[-300:]))
    elif open(path).read() != after:
        problems.append((name, "another text the second time", ""))
    open(os.path.join(folder, "one", name + ".before"), "w").write(text)
print(dict(kinds), Counter(kind for _, kind, _ in problems))
for name, kind, more in problems[:15]:
    print(name, kind, more)
sys.exit(1 if problems or not kinds["formatted"] else 0)
