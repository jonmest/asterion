"""Calls the functions of the standard library that need nothing outside with values by chance, on the
native target and in Node, and shows where the two differ.

python3 both.py <asterion> <folder> [seed] [cases for each function] [only functions with this text]
"""
import json
import os
import random
import re
import subprocess
import sys

ROOT = os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "..", "..")
DOCS = os.path.join(ROOT, "docs", "4-library.md")

TEXTS = [
    "", " ", "a", "ab", "abc", "a,b,,c", "A b C", "\u00e4", "a\u0308", "\u00df", "\u0130stanbul", "\u0391\u03a3 \u03a3", "\ufb01x",
    "\U0001f468\u200d\U0001f469\u200d\U0001f467 x", "\U0001f600", "\u05e9\u05dc\u05d5\u05dd", "\u2028", "\ufeffa", "\u00a0a\u00a0", "\u3000", "a\tb", "a\r\nb\n", "\n",
    "\\", "\"", "'", "`", "%", "%41", "%zz", "%ff", "%F0%9F%98%80", "+", "a+b", "a=b&c=d", "a=b=c&&=x&y", "?", "#", "/", "//", "/a//b/./c/../d.txt",
    "..", "../..", "a/..", ".profile", "a.tar.gz", "a.", "*.md", "**/*.{md,txt}", "[a-z]*", "src/a/b.md", "0", "-0", "+1", "1", "-1", "007", "1.5",
    "-1.50", "1e5", "1E-7", ".5", "5.", "NaN", "inf", "Infinity", "9007199254740993", "123456789012345678901234567890", "0.1", "1_000", "0x10", "\u0661",
    "2024-02-29", "2023-02-29", "2024-02-30", "0000-01-01", "-000001-12-31", "+012024-01-01", "2024-1-1", "1970-01-01T00:00:00Z", "2024-02-29T23:59:60Z",
    "2024-02-29T12:30:45.123456+05:30", "2024-02-29T12:30:45.123456789Z", "2024-02-29 12:30", "2024-02-29t12:30:00z", "24:00", "23:59:59.999999", "12:30", "7:05",
    "1h 30m", "90s", "1d", "PT1H30M", "P1D", "P1Y", "PT0.5S", "5m", "0s", "1.5h", "-1h", "3ms", "Sun, 06 Nov 1994 08:49:37 GMT", "Sunday, 06-Nov-94 08:49:37 GMT",
    "Sun Nov  6 08:49:37 1994", "UTC", "Europe/Stockholm", "europe/stockholm", "America/Santiago", "Australia/Lord_Howe", "Nowhere/Here", "Etc/GMT+5", "https://a.example/b/c?x=1#y", "HTTP://EXAMPLE.com:80/%7Ea/../b",
    "http://[::1]:8080/", "http://1.2.3/", "http://0x7f.1/", "ftp://x/y", "mailto:a@b", "javascript:alert(1)", "//host/x", "?q=1", "#f", "a b", "http://user:pw@x/", "http://x:99999/",
    "550e8400-e29b-41d4-a716-446655440000", "550E8400E29B41D4A716446655440000", "aGk=", "aGk", "aG k=", "__4", "+/8=", "68 69", "6869", "6G", "FFfe",
    "<b>&amp;</b>", "x\u0000y", "\u007f", "\u0085", "\u200b", "a" * 40, "ab" * 9, "\u01c5", "\u1e9e", "\u0149", "\u1fb3", "x\u0301\u0323", "\ud7ff", "\ue000", "\uffff", "\U0010ffff",
]
LETTERS = ["a", "b", "B", " ", "\n", "\r", "\t", ",", ".", "/", ":", "-", "0", "9", "%", "2", "\u00e4", "\u00df", "\u0130", "\u03a3", "\U0001f600", "\u0301", "\u2028", "\"", "\\", "&", "=", "T", "Z", "h", "\u0000"]


def quoted(text):
    out = ""
    for char in text:
        code = ord(char)
        if char in "\\\"":
            out += "\\" + char
        elif char == "$":
            out += "\\$"
        elif 32 <= code < 127:
            out += char
        else:
            out += "\\u{%x}" % code
    return '"' + out + '"'


RANGES = {
    "i8": (-128, 127), "i16": (-(2**15), 2**15 - 1), "i32": (-(2**31), 2**31 - 1), "i64": (-(2**63), 2**63 - 1),
    "u8": (0, 255), "u16": (0, 2**16 - 1), "u32": (0, 2**32 - 1), "u64": (0, 2**64 - 1), "usize": (0, 2**53 - 1),
}


class Maker:
    def __init__(self, seed):
        self.chance = random.Random(seed)

    def text(self):
        kind = self.chance.random()
        if kind < 0.6:
            return self.chance.choice(TEXTS)
        if kind < 0.85:
            return "".join(self.chance.choice(LETTERS) for _ in range(self.chance.randint(0, 8)))
        text = self.chance.choice(TEXTS)
        if text:
            at = self.chance.randrange(len(text))
            text = text[:at] + self.chance.choice(LETTERS) + text[at + self.chance.randint(0, 1):]
        return text

    def number(self, kind):
        low, high = RANGES[kind]
        pick = self.chance.random()
        if kind == "usize":
            number = self.chance.choice([0, 0, 1, 1, 2, 3, 4, 5, 7, 10, 20, 40]) if pick < 0.95 else high
        elif pick < 0.5:
            number = self.chance.randint(max(low, -12), 40)
        elif pick < 0.7:
            number = self.chance.choice([low, high, low + 1, high - 1, 0, 1])
        elif pick < 0.85:
            number = self.chance.choice([1970, 2024, 1000, 86400, 1735689600, 2**31, 2**53, 2**53 + 1, -(2**53) - 1, 10**15, 1735689600123456])
        else:
            number = self.chance.randint(low, high)
        number = min(max(number, low), high)
        return "(%d%s)" % (number, "" if kind == "i32" else kind)

    def float(self):
        return self.chance.choice([
            "0.0", "(-0.0)", "1.0", "(-1.0)", "0.5", "1.5", "2.5", "(-2.5)", "0.1", "1.005", "2.675", "1e21", "1e-7", "123456789.125", "1e300", "5e-324", "f64.infinity()",
            "f64.nan()", "(-f64.infinity())", "9007199254740993.0", "4.35", "0.000001", "%r" % self.chance.uniform(0, 1000), "%r" % self.chance.uniform(0, 1),
        ])

    def of(self, kind, depth=0):
        """An expression of this type, or an exception for a type that nobody here makes."""
        kind = kind.strip()
        for word in ("local ", "kept "):
            if kind.startswith(word):
                kind = kind[len(word):]
        if kind == "String":
            return quoted(self.text())
        if kind in RANGES:
            return self.number(kind)
        if kind == "f64":
            return self.float()
        if kind == "f32":
            return "(%s).to_f32()" % self.float()
        if kind == "Bool":
            return self.chance.choice(["true", "false"])
        if kind == "Char":
            text = self.text() or "a"
            return "Char.from_code(%du32).expect(\"a character\")" % ord(self.chance.choice(text))
        if kind == "()" or kind == "Unit":
            return "()"
        if kind == "Decimal":
            pool = ["0", "1", "-1", "0.10", "2.345", "-2.5", "1000000000000000000000.01", "0.000000000000000000001", "3", "7", "%d.%02d" % (self.chance.randint(-999, 999), self.chance.randint(0, 99))]
            return 'decimal"%s"' % self.chance.choice(pool)
        if kind == "Date":
            pick = self.chance.random()
            if pick < 0.9:
                year = self.chance.choice([1, 4, 1582, 1600, 1899, 1900, 1970, 1999, 2000, 2023, 2024, 2026, 2100, 9999])
                return "Date.new(%d, %d, %d).expect(\"a date\")" % (year, self.chance.randint(1, 12), self.chance.choice([1, 2, 15, 27, 28]))
            return self.chance.choice(['date"2024-02-29"', 'date"2023-12-31"', 'date"2020-12-31"', 'date"2027-01-31"', 'date"2027-01-01"', 'Date.new(-5, 3, 1).expect("a date")', 'Date.new(200000, 12, 31).expect("a date")'])
        if kind == "Duration":
            pool = ["0", "1", "999", "1000", "1000000", "86400000000", "90061001001", "3600000000", "%d" % self.chance.randint(0, 10**12), "9223372036854775807"]
            return "Duration.micros(%s)" % self.chance.choice(pool)
        if kind == "Time":
            pool = ["0", "-1", "1735689600000000", "1709209845123456", "-2208988800000000", "1711846800000000", "%d" % self.chance.randint(-(10**16), 10**16), "253402300799999999", "253402300800000000", "-62135596800000001", "9223372036854775807", "-9223372036854775808"]
            return "Time.from_unix_micros(%s)" % self.chance.choice(pool)
        if kind == "TimeOfDay":
            return 'TimeOfDay.new(%d, %d, second: %d).expect("a time")' % (self.chance.randint(0, 23), self.chance.randint(0, 59), self.chance.randint(0, 59))
        if kind == "LocalDateTime":
            return "%s.at(%s)" % (self.of("Date"), self.of("TimeOfDay"))
        if kind == "Zone":
            return 'Zone.parse("%s").expect("a zone")' % self.chance.choice(["UTC", "Europe/Stockholm", "America/New_York", "Asia/Kolkata", "Australia/Lord_Howe", "Pacific/Apia", "America/Santiago", "Asia/Kathmandu"])
        if kind == "Week":
            return "Week { year: %d, number: %d }" % (self.chance.choice([2020, 2021, 2024, 2026, 1]), self.chance.choice([0, 1, 2, 26, 52, 53, 54]))
        if kind == "Weekday":
            return self.chance.choice(["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"])
        if kind == "AtChange":
            return self.chance.choice(["Usual", "Earlier", "Later"])
        if kind == "Pattern":
            parts = ["Year", "Month", "MonthNumber", "MonthName", "MonthShort", "Day", "DayNumber", "WeekdayName", "WeekdayShort", "WeekOfYear", "WeekYear", "Hour", "HourNumber", "Hour12", "AmPm", "Minute", "Second", "Millis", "Micros", "Offset"]
            pool = ['pattern"${Day}.${Month}.${Year}"', 'pattern"${Year}-${Month}-${Day}T${Hour}:${Minute}:${Second}${Offset}"', 'pattern"${Year}-W${WeekOfYear}"', 'pattern"${WeekYear} ${WeekOfYear} ${WeekdayShort}"']
            pool.append('pattern"' + self.chance.choice(["", " ", "x"]).join("${%s}" % self.chance.choice(parts) for _ in range(self.chance.randint(1, 5))) + '"')
            return self.chance.choice(pool)
        if kind == "Url":
            return 'Url.parse("%s").expect("a URL")' % self.chance.choice(["https://a.example/b/c?x=1#y", "http://a.example", "http://[::1]:8080/a%20b/?q=%C3%A4", "https://a.example/a/../b/;c"])
        if kind == "Number":
            return "Number.from_f64(%s)" % self.float() if self.chance.random() < 0.5 else "Number.new(%s)" % self.number("i64").strip("()")
        if kind == "Value":
            pool = ["Null", "Boolean(true)", "Value.Text(%s)" % self.of("String"), "Value.Number(%s)" % self.of("Number"), "Value.List([Null, Boolean(false)])", "Object([(\"a\", Null), (\"b\", Boolean(true))])", "Value.Bytes([1, 2, 255])"]
            return self.chance.choice(pool)
        if kind == "Uuid":
            return 'Uuid.parse("550e8400-e29b-41d4-a716-44665544%04x").expect("an id")' % self.chance.randint(0, 65535)
        if kind == "Ordering":
            return self.chance.choice(["Less", "Equal", "Greater"])
        if kind == "Html":
            return "html\"<p>${%s}</p>\"" % self.of("String")
        if kind == "Format":
            return self.chance.choice(["Gzip", "Zstd", "Brotli"])
        if kind == "CompressLevel":
            return self.chance.choice(["Fastest", "Usual", "Smallest"])
        made = re.fullmatch(r"(\w+)\[(.*)\]", kind, re.S)
        if made:
            name, inside = made.group(1), split(made.group(2))
            count = self.chance.choice([0, 1, 2, 3, 5, 9]) if depth == 0 else self.chance.randint(0, 3)
            if name == "Array":
                made = ", ".join(self.of(inside[0], depth + 1) for _ in range(count))
                return "Array.new_of([%s])" % made if False else ("[%s]" % made if made else "empty_%s()" % slug(inside[0], self))
            if name in ("Set", "List", "Queue"):
                return "%s.from_array(%s)" % (name, self.of("Array[%s]" % inside[0], depth))
            if name == "Map":
                return "Map.from_array(%s)" % self.of("Array[(%s, %s)]" % tuple(inside), depth)
            if name == "Range":
                low, high = self.of(inside[0]), self.of(inside[0])
                base = "(%s%s%s)" % (low, self.chance.choice(["..", "..="]), high)
                if self.chance.random() < 0.4:
                    base += ".step_by(%d)" % self.chance.randint(1, 4)
                if self.chance.random() < 0.4:
                    base += ".reverse()"
                return base
            if name == "Option":
                return "Some(%s)" % self.of(inside[0], depth + 1)
            if name == "Result":
                return "good_%s(%s)" % (slug(kind, self), self.of(inside[0], depth + 1))
        if kind.startswith("("):
            return "(%s)" % ", ".join(self.of(part, depth + 1) for part in split(kind[1:-1]))
        if kind.startswith("fn("):
            return self.closure(kind)
        raise KeyError(kind)

    def closure(self, kind):
        end = closing(kind, 2)
        takes = [part for part in split(kind[3:end])]
        rest = kind[end + 1:].strip()
        gives = rest[2:].strip()
        names = ["one", "two", "three"][:len(takes)]
        fitting = [name for name, take in zip(names, takes) if take.strip() == gives]
        body = None
        if fitting and self.chance.random() < 0.7:
            body = self.chance.choice(fitting)
        elif gives == "Bool" and takes and takes[0].strip() in ("i32", "String"):
            body = "one %s %s" % (self.chance.choice(["<", ">", "==", ">="]), self.of(takes[0]))
        elif gives == "Ordering" and len(takes) == 2:
            body = self.chance.choice(["one.compare(two)", "two.compare(one)"])
        else:
            body = self.of(gives, 1)
        names = [name if re.search(r"\b%s\b" % name, body) else "_" for name in names]
        return "fn(%s) %s" % (", ".join(names), body)


def slug(kind, maker):
    name = re.sub(r"\W+", "_", kind).strip("_").lower()
    maker.empties = getattr(maker, "empties", {})
    maker.empties[name] = kind
    return name


def split(text):
    parts, depth, start = [], 0, 0
    for at, char in enumerate(text):
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(text[start:at])
            start = at + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


def closing(text, start):
    depth = 0
    for at in range(start, len(text)):
        if text[at] in "([{":
            depth += 1
        elif text[at] in ")]}":
            depth -= 1
            if depth == 0:
                return at
    raise ValueError(text)


def signatures():
    """(module, receiver or None, name, parameters, result) of each public function."""
    text = open(DOCS).read()
    module, receiver = None, None
    lines = text.split("\n")
    at = 0
    while at < len(lines):
        line = lines[at]
        head = re.match(r"## `(std/[\w/]+)`", line)
        if head or line.startswith("## "):
            module, receiver = (head.group(1) if head else "prelude"), None
        head = re.match(r"### Functions of `(\w+)`", line)
        if head:
            receiver = head.group(1)
        elif line.startswith("### "):
            receiver = None
        if line.startswith("fn "):
            whole = line
            while at + 1 < len(lines) and lines[at + 1].strip() and not lines[at + 1].startswith(("```", "///", "fn ")):
                at += 1
                whole += " " + lines[at].strip()
            start = closing(whole, whole.index("[")) + 1 if re.match(r"fn \w+\[", whole) else whole.index("(")
            end = closing(whole, start)
            name = re.match(r"fn (\w+)", whole).group(1)
            generics = split(whole[whole.index("[") + 1:closing(whole, whole.index("["))]) if whole[3 + len(name)] == "[" else []
            result = whole[end + 1:].strip()
            yield module, receiver, name, generics, split(whole[start + 1:end]), result[2:].strip()
        at += 1


TYPES = {"T": ["i32", "String", "(i32, String)"], "K": ["i32", "String"], "V": ["String", "i32"], "A": ["i32"], "B": ["String", "i32"], "X": ["String"], "Y": ["i32"], "F": ["f64", "f32"], "N": ["i32", "i64", "u8"], "E": ["()"], "I": None, "S": ["i32"]}
# Functions whose parameters need a value of a type that nobody makes, or that wait.
IMPORTS = """import std/core/decimal with Decimal
import std/core/list with List
import std/core/queue with Queue
import std/encoding with Number, Value
import std/encoding/base64
import std/encoding/hex
import std/net/urls with Url
import std/system/paths
import std/system/uuid with Uuid
import std/text/encodings
import std/text/html with Html
import std/time with AtChange, Date, DatePart, Duration, LocalDateTime, Pattern, Time, TimeOfDay, Week, Weekday, Zone, date, pattern
"""
MODULES = {"std/net/urls": "urls", "std/system/paths": "paths", "std/encoding/base64": "base64", "std/encoding/hex": "hex", "std/text/encodings": "encodings", "std/time": "time"}
DOTTED = {"at", "start_of_day", "to_local", "offset_seconds"}
WANTED = {"std/core/array": "Array", "std/core/char": "Char", "std/core/list": "List", "std/core/queue": "Queue", "std/core/string": "String", "std/core/decimal": "Decimal"}


RECEIVERS = set("Array Char Date Decimal Duration Html List LocalDateTime Map Number Option Ordering Pattern Queue Range Set String Time TimeOfDay Url Uuid Value Zone".split())


def calls(maker, cases, only):
    for module, receiver, name, generics, takes, gives in signatures():
        if module in WANTED and receiver is None:
            receiver = WANTED[module]
        if receiver is None and module not in MODULES:
            continue
        if only and only not in "%s.%s" % (receiver or module, name):
            continue
        if "Async" in gives or "Clock" in gives or "Random" in gives or "Stream" in gives or "Writer" in gives or "tag" == name:
            continue
        if name in ("repeat", "pad_start", "pad_end") and receiver != "Array":
            pass
        if receiver and receiver not in RECEIVERS or name == "all" and receiver == "Zone":
            continue
        for _ in range(cases):
            kinds = {}
            for generic in generics:
                letter = re.match(r"\w+", generic).group(0)
                if letter in ("A", "B") and name in ("zip",):
                    kinds[letter] = maker.chance.choice(["i32", "String"])
                elif TYPES.get(letter):
                    pool = TYPES[letter]
                    if "Eq" in generic or "Ord" in generic or letter != "T":
                        pass
                    kinds[letter] = maker.chance.choice(pool)
            try:
                given = []
                for take in takes:
                    named, kind = take.split(":", 1)
                    if kind.strip() in ("Array[String]",) and name in ("date", "time", "duration", "pattern", "html"):
                        raise KeyError("a tag")
                    default = None
                    if "=" in kind and not kind.strip().startswith("fn"):
                        kind, default = kind.rsplit("=", 1)
                    if default and maker.chance.random() < 0.4:
                        continue
                    for letter, chosen in kinds.items():
                        kind = re.sub(r"\b%s\b" % letter, lambda _: chosen, kind)
                    kind = re.sub(r" does (\([^()]*\)|\w+(\[[^\]]*\])?)", "", kind.strip())
                    value = maker.of(kind)
                    given.append("%s: %s" % (named.strip(), value) if default else value)
                    if named.strip() in ("count", "size", "places") and "9007199254740991" in value and name in ("repeat", "pad_start", "pad_end", "to_fixed"):
                        raise KeyError("too much")
            except KeyError as missing:
                skipped.setdefault(str(missing), set()).add("%s.%s" % (receiver or module, name))
                continue
            before = receiver if receiver else MODULES[module]
            if receiver is None and name in DOTTED:
                yield "(%s).%s(%s)" % (given[0], name, ", ".join(given[1:]))
                continue
            yield "%s.%s(%s)" % (before, name, ", ".join(given))


skipped = {}


def results(asterion, target, path, first):
    """What each call gave: the text of its value, and whether its test ended well."""
    done = subprocess.run([asterion, "test", "--target", target, "--color", "never", path], capture_output=True, text=True, errors="replace")
    found = {}
    for line in done.stderr.split("\n"):
        head = re.match(r"\S*both_test\.ast:(\d+): (.*)", line)
        if head:
            at = int(head.group(1)) - first
            found[at] = found.get(at, "") + head.group(2)
    for line in done.stdout.split("\n"):
        head = re.match(r"(ok|failed) both_test: c(\d+)(.*)", line)
        if head:
            at = int(head.group(2))
            found[at] = found.get(at, "") + " | " + head.group(1) + head.group(3)
    return found


def main():
    asterion, folder = sys.argv[1], sys.argv[2]
    os.makedirs(folder, exist_ok=True)
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    cases = int(sys.argv[4]) if len(sys.argv) > 4 else 6
    only = sys.argv[5] if len(sys.argv) > 5 else None
    maker = Maker(seed)
    made = list(calls(maker, cases, only))
    path = os.path.join(folder, "both_test.ast")
    helpers = "".join("fn empty_%s() -> Array[%s] { [] }\n" % pair for pair in sorted(getattr(maker, "empties", {}).items()))
    before = IMPORTS + "\n" + helpers + "\n"
    first = before.count("\n") + 1
    # What does not compile is left out, and counted: a type that nothing says, for example.
    while True:
        with open(path, "w") as file:
            file.write(before + "".join('test "c%d" { echo(%s) }\n' % (at, call) for at, call in enumerate(made)))
        checked = subprocess.run([asterion, "check", "--json", path], capture_output=True, text=True)
        wrong = {}
        for line in checked.stdout.split("\n") + checked.stderr.split("\n"):
            if '"severity":"error"' in line:
                found = json.loads(line)
                wrong.setdefault(found["location"]["line"] - first, found["message"])
        if not wrong:
            if checked.returncode != 0:
                print(checked.stdout[-500:], checked.stderr[-500:])
            break
        if min(wrong) < 0:
            print(wrong)
            break
        for at, why in sorted(wrong.items())[:12]:
            print("does not compile:", made[at], "\n   ", why)
        print("left out:", len(wrong))
        made = [call for at, call in enumerate(made) if at not in wrong]
    print("%d calls of %d functions" % (len(made), len({call.split("(")[0] for call in made})))
    if os.environ.get("SKIPPED"):
        for why, names in sorted(skipped.items()):
            print("left out for", why, ":", " ".join(sorted(names)))
    ends = [results(asterion, target, path, first) for target in ("native", "browser")]
    print("results:", len(ends[0]), len(ends[1]))
    different = 0
    for at, call in enumerate(made):
        one, two = (found.get(at, "nothing") for found in ends)
        if one != two:
            different += 1
            if different <= 25:
                print("DIFFERENT %s\n  native:  %s\n  browser: %s" % (call, one[-500:], two[-500:]))
    print("%d different" % different)
    sys.exit(1 if different or not made else 0)


if __name__ == "__main__":
    main()
