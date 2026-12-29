"""Changes programs of the tests by chance in ways that keep them programs, and compares what `check` says, the native
target, and Node: the compiler never makes a mistake of its own, and both targets say the same.

python3 mutants.py <asterion> <folder> [seed] [seconds]
"""
import os, random, re, resource, subprocess, sys, time
from collections import Counter

HERE = os.path.dirname(os.path.realpath(__file__))
ROOT = os.path.join(HERE, "..", "..", "..")
asterion, folder = sys.argv[1], sys.argv[2]
seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
seconds = int(sys.argv[4]) if len(sys.argv) > 4 else 100
chance = random.Random(seed)
os.makedirs(folder, exist_ok=True)
TOKEN = re.compile(r'''//[^\n]*|"""(?:.|\n)*?"""|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])+'|\w+|\n|[ \t]+|=>|->|\|>|\.\.=|\.\.|==|!=|<=|>=|&&|\|\||[+\-*/%]=|.''')
base = os.path.join(ROOT, "tests", "conformance")
sources = [os.path.join(base, line.strip()) for line in open(os.path.join(ROOT, "tests", "native.txt")) if line.strip() and not line.startswith("#")]
# A browser lists other time zones than the native target has, which the documentation of `Zone.all` says, and a changed test
# prints how many there are.
OTHER = {"PRG_137_zones.ast"}
sources = [path for path in sources if path.endswith(".ast") and os.path.exists(path) and os.path.basename(path) not in OTHER]
WORDS = set("fn let mut if else match for while in return break continue handle resume with does type effect trait impl deriving pub import test assert true false loop defer local kept opaque self Self as".split())


def changed(text):
    lines = text.split("\n")
    for _ in range(chance.choice([1, 1, 1, 2, 2, 3])):
        parts = TOKEN.findall("\n".join(lines))
        kind = chance.random()
        names = [n for n, part in enumerate(parts) if re.fullmatch(r"[a-z_]\w*", part) and part not in WORDS]
        types = [n for n, part in enumerate(parts) if re.fullmatch(r"[A-Z]\w*|i32|i64|u8|usize|f64|u64", part)]
        numbers = [n for n, part in enumerate(parts) if re.fullmatch(r"\d+", part)]
        signs = [n for n, part in enumerate(parts) if part in ("+", "-", "*", "/", "%", "<", ">", "==", "!=", "<=", ">=", "&&", "||", "+=", "-=")]
        if kind < 0.25 and names:
            one, two = chance.choice(names), chance.choice(names)
            parts[one] = parts[two]
        elif kind < 0.35 and types:
            one, two = chance.choice(types), chance.choice(types)
            parts[one] = parts[two]
        elif kind < 0.5 and numbers:
            parts[chance.choice(numbers)] = chance.choice(["0", "1", "2", "3", "7", "255", "256", "2147483647", "2147483648", "4294967295", "9007199254740993", "0.5"])
        elif kind < 0.6 and signs:
            parts[chance.choice(signs)] = chance.choice(["+", "-", "*", "/", "%", "<", ">", "==", "!=", "<=", ">=", "&&", "||"])
        elif kind < 0.65:
            truths = [n for n, part in enumerate(parts) if part in ("true", "false")]
            if truths:
                n = chance.choice(truths)
                parts[n] = "false" if parts[n] == "true" else "true"
        elif kind < 0.7:
            marks = [n for n, part in enumerate(parts) if part == "?"]
            if marks:
                del parts[chance.choice(marks)]
        else:
            lines = "".join(parts).split("\n")
            at = chance.randrange(len(lines))
            if kind < 0.8:
                del lines[at]
            elif kind < 0.9:
                lines.insert(chance.randrange(len(lines)), lines[at])
            else:
                other = chance.randrange(len(lines))
                lines[at], lines[other] = lines[other], lines[at]
            continue
        lines = "".join(parts).split("\n")
    return "\n".join(lines)


def with_limit():
    """A program can ask for more memory than there is. Node takes addresses that it does not use, and has a limit."""
    resource.setrlimit(resource.RLIMIT_AS, (8 << 30, 8 << 30))


def run(*words):
    limit = None if "browser" in words else with_limit
    try:
        done = subprocess.run([asterion, *words], capture_output=True, text=True, errors="replace", timeout=25, cwd=folder, preexec_fn=limit)
    except subprocess.TimeoutExpired:
        return None, "", ""
    return done.returncode, done.stdout, done.stderr


def is_bad(code, text):
    return code is None or code not in (0, 1, 2, 101) or "made a mistake" in text or "panicked at" in text or "SyntaxError" in text or "TypeError" in text or "ReferenceError" in text


count = Counter()
until = time.time() + seconds
number = 0
while time.time() < until:
    number += 1
    source = chance.choice(sources)
    path = os.path.join(folder, "t%d.ast" % (number % 20))
    text = changed(open(source).read())
    open(path, "w").write(text)

    def found(kind, more):
        count[kind] += 1
        kept = os.path.join(folder, "found_%d_%d.ast" % (seed, number))
        open(kept, "w").write(text)
        print("FOUND", kind, os.path.basename(source), kept, more.strip()[:500].replace("\n", " | "), flush=True)

    code, out, err = run("check", path)
    if is_bad(code, out + err):
        found("check", out[-400:] + err[-400:])
        continue
    if code != 0:
        count["refused"] += 1
        continue
    count["compiled"] += 1
    ends = []
    for target in ("native", "browser"):
        code, out, err = run("test", "--time-limit", "5", "--target", target, path)
        if code is not None:
            # A browser leaves some calls out of the list of a panic.
            out = re.sub(r"(?m)^\s+(\S+:\d+( in .*)?|\.\.\. the same.*)\n", "", re.sub(r" \(\d+\.\d+s\)", "", out))
        ends.append((code, out, re.sub(r"(?s)warning\[.*?\n\n", "", err)))
    if any("did not end within" in out or "no memory left" in out or "ran out of memory" in out for _, out, _ in ends):
        count["too much"] += 1
    elif any(is_bad(code, out + err) for code, out, err in ends):
        found("crash", ends[0][1][-300:] + ends[0][2][-300:] + " ### " + ends[1][1][-300:] + ends[1][2][-300:])
    elif ends[0][:2] != ends[1][:2]:
        a, b = ends[0][1].split("\n"), ends[1][1].split("\n")
        first = next(((x, y) for x, y in zip(a, b) if x != y), (a[-1:], b[-1:]))
        found("different", str(first))
    else:
        count["the same"] += 1
print(seed, number, dict(count))
sys.exit(1 if count["check"] or count["crash"] or count["different"] or not count["the same"] else 0)
