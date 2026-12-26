"""Calls every function of the library that needs nothing outside with the values at the edges of its types: the empty
text, a zero character, `NaN`, the largest number, an empty array. It shows where the native target and Node differ, and
which function panics although its comment does not say so.

python3 every.py <asterion> <folder> [seed] [calls for each function] [only functions with this text]

It reads the functions from the documentation, so a new one takes part by itself. `every.txt` names those that are left
out, with the reason, and a function that is neither called nor named there is a failure.
"""
import itertools
import json
import os
import re
import subprocess
import sys

import both

HERE = os.path.dirname(os.path.realpath(__file__))
WHOLE = {"i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize"}
WIDTHS = {"i8": 8, "i16": 16, "i32": 32, "i64": 64, "u8": 8, "u16": 16, "u32": 32, "u64": 64, "usize": 53}

TEXTS = [
    "", " ", "a", "\u0000", "a\u0000b", "\n", "a\r\nb", "\r", "\t", "a,b;c", "/", "..", "a/../b", "%", "%2e%2e", "%00", "=", "&",
    "\"", "\\", "'", "<b>", "\u202ea\u202c", "\u2066x\u2069", "\u00e4", "a\u0308", "\u0130", "\u00df", "\U0001f600", "\U0001f468\u200d\U0001f469",
    "\ufeff", "\u2028", "\uffff", "\U0010ffff", "0", "-0", "-1", "1e999", "NaN", "x" * 3000,
]
FLOATS = [
    "0.0", "(-0.0)", "1.0", "(-1.5)", "0.5", "2.5", "1e21", "1e-7", "5e-324", "1.7976931348623157e308", "(-1.7976931348623157e308)",
    "9007199254740993.0", "f64.infinity()", "(-f64.infinity())", "f64.nan()",
]
# What a text has to look like for the function to do more than to refuse it.
FITTING = {
    "json": ["{}", "[]", "null", "\"a\"", "[1,2]", "{\"a\":1}", "{\"a\":1,\"a\":2}", "1e400", "-0", "\"\\ud800\"", "\"\\u0000\"", "[" * 3000, "[[1]"],
    "yaml": ["a: 1", "- 1\n- 2", "~", "a: &x 1\nb: *x", "? a\n: b", "|\n a\n", "--- 1\n--- 2", "'a", "a: b: c", "[" * 3000, "!!int '1'"],
    "toml": ["a = 1", "a = 1\na = 2", "[a]\nb = 1", "a = \"\\u0000\"", "a.b = 1\na = 2", "a = 1979-05-27", "a = inf", "a = [1, 'b']"],
    "csv": ["a,b\n1,2", "a\n\"", "a,a\n1,2", "a\n\n1", "\"a\"b", "a,b\n1", "\ufeffa\n1"],
    "regex": ["a*", "(", "[a-", "a{2,1}", "a{999999}", "(?<x>a)", "\\", "(a*)*", "^$", "\\b", "(?i)\u0130", "a|"],
    "urls": ["http://a/b?c=d#e", "http://[::1]:80/", "HTTP://A:080/%zz", "http://a:65536/", "?q", "//x", "a:b", "http://\u00e4.de/", "http://1.2.3.4.5/"],
    "time": ["2024-02-29", "2024-02-30", "-000001-01-01", "24:00", "2024-06-30T23:59:60Z", "P1D", "1h 5m", "Europe/Stockholm", "9999-12-31T23:59:59.999999999Z", "Thu, 01 Jan 1970 00:00:00 GMT"],
    "hex": ["00", "0", "0g", "FFff", "+f"],
    "base64": ["AA==", "AA=", "AA", "A", "-_", "+/", "AB=="],
    "uuid": ["00000000-0000-0000-0000-000000000000", "{00000000-0000-0000-0000-000000000000}"],
    "trace": ["00-" + "a" * 32 + "-" + "b" * 16 + "-01", "00-" + "0" * 32 + "-" + "b" * 16 + "-01", "ff-" + "a" * 32 + "-" + "b" * 16 + "-01"],
}


def quoted(text):
    return both.quoted(text)


class Maker(both.Maker):
    """Values at the edges in the place of those by chance."""

    fitting = ()
    is_walked = False

    def edges(self, kind):
        """Expressions of a type, the shortest and the strangest."""
        kind = re.sub(r"^(local|kept) ", "", kind.strip())
        if kind == "String":
            return [quoted(text) for text in list(self.fitting) * 2 + TEXTS]
        if kind in WHOLE:
            low, high = both.RANGES[kind]
            numbers = [0, 1, 2, 3, 10, WIDTHS[kind] - 1, WIDTHS[kind], high - 1, high]
            if low < 0:
                numbers += [-1, -2, low + 1, low]
            return ["(%d%s)" % (number, "" if kind == "i32" else kind) for number in numbers]
        if kind == "f64":
            return FLOATS
        if kind == "f32":
            return ["(%s).to_f32()" % number for number in FLOATS]
        if kind == "Bool":
            return ["false", "true"]
        if kind == "Char":
            return ["Char.from_code(%du32).expect(\"a character\")" % ord(char) for char in "a \u0000\n,\"\\\u0130\u00df\U0001f600\U0010ffff09Z"]
        if kind == "Array[u8]":
            return ["empty_u8()", "[0u8]", "[255u8, 254u8]", "[195u8, 164u8]", "[97u8, 0u8, 98u8]", "[237u8, 160u8, 128u8]", "Array.repeat(7u8, 70000)", "[13u8, 10u8]"] + [
                "%s.to_bytes()" % quoted(text) for text in self.fitting
            ]
        if kind == "Duration":
            return ["Duration.micros(%s)" % micros for micros in ["0", "1", "999999", "1000000", "86400000000", "9223372036854775807"]]
        if kind == "Time":
            return ["Time.from_unix_micros(%s)" % micros for micros in ["0", "-1", "9223372036854775807", "-9223372036854775808", "253402300800000000", "-62135596800000001"]]
        if kind == "Date":
            return ["Date.new(%s).expect(\"a date\")" % parts for parts in ["1970, 1, 1", "2024, 2, 29", "2023, 12, 31", "0, 1, 1", "-9999, 1, 1", "9999, 12, 31", "2021, 1, 3"]]
        if kind == "TimeOfDay":
            return ["TimeOfDay.midnight()", 'TimeOfDay.parse("23:59:59.999999").expect("a time")', 'TimeOfDay.new(12, 0).expect("a time")']
        if kind == "Decimal":
            return ['decimal"%s"' % text for text in ["0", "-0.00", "1", "-1.5", "0.005", "99999999999999999999999999.995", "0.00000000000000000000000001", "9223372036854775807", "9223372036854775808"]]
        if kind == "Value":
            return ["Null", "Boolean(false)", "Value.Text(\"\")", "Value.Text(\"\\u{0}\")", "Value.Number(Number.from_f64(f64.nan()))", "Value.Number(Number.from_u64(18446744073709551615))",
                    "Value.Number(Number.from_f64(-0.0))", "Value.List([])", "Object([])", "Object([(\"\", Null), (\"\", Boolean(true))])", "Value.Bytes([0, 255])",
                    "Object([(\"a\", Object([(\"b\", Value.List([Null, Value.Text(\"1\")]))]))])", "Value.Text(\"\U0001f600\\n\")".replace("\U0001f600", "\\u{1f600}")]
        if kind == "Number":
            return ["Number.from_f64(%s)" % number for number in FLOATS] + ["Number.new(9223372036854775807)", "Number.from_u64(18446744073709551615)", 'Number.from_decimal(decimal"0.10")']
        if kind == "Array[(String, Array[u8])]":
            return ["[]", "[(\"\", [])]", "[(\"0001-a.sql\", [97u8]), (\"1-b.sql\", [98u8])]", "[(\"a/2.sql\", [255u8])]"]
        if kind == "Range[i32]" and self.is_walked:
            # Those that a loop can go through, also at the ends of the type.
            return ["(0..0)", "(3..1)", "(0..=0)", "(0..5)", "(2147483645..=2147483647)", "(-2147483648..=-2147483647)", "(2147483640..=2147483647).step_by(5)", "(0..=5).step_by(9007199254740991)", "(-2147483648..=2147483647).step_by(2147483647)", "(2147483645..=2147483647).reverse()"]
        made = re.fullmatch(r"(Array|Option)\[(.*)\]", kind, re.S)
        if made:
            inside = self.edges(made[2])
            if made[1] == "Option":
                return ["None"] + ["Some(%s)" % value for value in inside[:6] + inside[-2:]]
            some = [value for value in inside if len(value) < 400]
            name = both.slug(made[2], self)
            return ["empty_%s()" % name, "[%s]" % some[0], "[%s, %s]" % (some[0], some[0]), "[%s]" % ", ".join(some[:9]), "[%s]" % ", ".join(some[-9:]), "[%s]" % ", ".join(reversed(some))]
        return [self.of(kind) for _ in range(6)]


# The types that a parameter stands for.
KINDS = {
    "Integer": ["i8", "i32", "i64", "u8", "u32", "u64", "usize"], "Float": ["f32", "f64"], "Numeric": ["i8", "i32", "i64", "u16", "u64", "usize", "f32", "f64"],
    "Ord": ["i32", "String", "f64", "(i32, String)", "Array[i32]"], "Eq": ["i32", "String", "f64", "Array[String]"],
}
ITERS = {"Array[i32]": "i32", "Range[i32]": "i32", "Set[String]": "String", "Map[String, i32]": "(String, i32)", "List[i32]": "i32"}
TYPES = dict(both.TYPES, N=["i32", "i64", "u8"], I=["Array[i32]"], K=["i32", "String"], V=["i32"], A=["i32"], X=["String"], Y=["i32"], M=["String"])

# Where a function is called with the name of its module, and what it needs to be imported.
MODULES = {
    "std/net/urls": ("urls", "urls"), "std/system/paths": ("paths", None), "std/encoding/base64": ("base64", "base64"), "std/encoding/hex": ("hex", "hex"),
    "std/text/encodings": ("encodings", None), "std/time": ("time", "time"), "std/encoding/json": ("json", "json"), "std/encoding/yaml": ("yaml", "yaml"), "std/encoding/toml": ("toml", "toml"),
    "std/encoding/csv": ("csv", "csv"), "std/text/regex": ("regex", "regex"), "std/text/html": ("html", None), "std/observe/log": ("log", None), "std/observe/trace": ("trace", "trace"),
    "std/net/http": ("http", None), "std/database/redis": ("redis", None), "std/encoding/compress": ("compress", None), "std/crypto": ("crypto", None),
    "std/web/page": ("page", None),
}
NATIVE = {"std/encoding/compress", "std/crypto", "std/crypto/keys", "std/crypto/jwt", "std/system/tar", "std/system/zip", "std/database/redis", "std/database"}
OWNERS = {"std/core/array": "Array", "std/core/char": "Char", "std/core/list": "List", "std/core/queue": "Queue", "std/core/string": "String", "std/core/decimal": "Decimal"}
FITTING_OF = {"Url": "urls", "Date": "time", "Time": "time", "TimeOfDay": "time", "LocalDateTime": "time", "Duration": "time", "Zone": "time", "Uuid": "uuid", "Regex": "regex"}
# Lengths that nobody has the memory for. A test of its own says what they do.
LONG = {"repeat", "pad_start", "pad_end", "to_fixed", "to_base"}


def functions(path):
    """Every function with its comment: module, owner, trait or effect around it, name, parameters, and result."""
    module, owner, around, comment, code = "", "", None, [], False
    lines = open(path).read().split("\n")
    at = -1
    while at + 1 < len(lines):
        at += 1
        line = lines[at]
        if line.startswith("```"):
            code, around, comment = line.startswith("```ml") and not code, None, []
        elif not code and line.startswith("## "):
            head = re.match(r"## `(std/[\w/]+)`", line)
            module, owner = head[1] if head else "prelude", ""
        elif not code and line.startswith("### "):
            head = re.match(r"### Functions of `(\w+)`", line)
            owner = head[1] if head else ""
        elif code:
            head = re.match(r"pub (trait|effect) (\w+)", line)
            whole = re.match(r" *fn (\w+)", line)
            if head:
                around, comment = (head[1], head[2]), []
            elif line.startswith("}"):
                around = None
            elif line.strip().startswith("///"):
                comment.append(line.strip()[3:].strip())
            elif not line.strip():
                comment = []
            elif whole and (line[0] != " " or around):
                text = line.strip()
                while at + 1 < len(lines) and (text.count("(") > text.count(")") or text.count("[") > text.count("]") or lines[at + 1].strip().startswith("does ")):
                    at += 1
                    text += " " + lines[at].strip()
                yield dict(split_signature(text), module=module, owner=owner, around=around, comment=" ".join(comment))


def split_signature(text):
    name = re.match(r"fn (\w+)", text)[1]
    rest = text[3 + len(name):]
    generics = []
    if rest.startswith("["):
        end = both.closing(rest, 0)
        generics, rest = both.split(rest[1:end]), rest[end + 1:]
    end = both.closing(rest, 0)
    takes = []
    for part in both.split(rest[1:end]):
        label, kind = part.split(":", 1) if ":" in part else (part.replace("local ", ""), "Self")
        default = None
        found = re.search(r" = ([^=>]+)$", kind)
        if found:
            kind, default = kind[:found.start()], found[1]
        takes.append((label.strip(), kind.strip(), default))
    gives = rest[end + 1:].strip()
    gives = gives[2:].strip() if gives.startswith("->") else "Unit " + gives
    result, _, does = gives.partition(" does ")
    return dict(name=name, generics=generics, takes=takes, result=result.strip().rstrip(" {"), does=does.strip())


def without_effects(kind):
    return re.sub(r" does (\([^()]*\)|\w+(\[[^\]]*\])?)", "", kind)


def put(kinds, text):
    for letter, chosen in kinds.items():
        text = re.sub(r"\b%s\b(?!\.)" % letter, lambda _, chosen=chosen: chosen, text)
    return text


def calls_of(maker, one, most):
    """(expression, type of its result or None) for one function, or KeyError with the reason why there is none."""
    does = [part for part in both.split(one["does"].strip("()")) if part and part != "E"]
    if any(not part.startswith("Fail[") for part in does):
        raise KeyError("it has the effect " + ", ".join(does))
    around, owner = one["around"], one["owner"] or OWNERS.get(one["module"], "")
    where = MODULES.get(one["module"])
    maker.fitting = ()
    maker.is_walked = bool(around) and around[1] == "Iter"
    kind_of_text = FITTING_OF.get(owner) or (where and where[1])
    if kind_of_text:
        maker.fitting = FITTING[kind_of_text]
    choices = [{}]
    if around:
        if around[0] == "effect":
            raise KeyError("it is an operation of an effect")
        if around[1] == "Iter":
            choices = [{"Self": each, "Self.Item": item} for each, item in ITERS.items()]
        elif around[1] in KINDS:
            choices = [{"Self": each} for each in KINDS[around[1]]]
        else:
            raise KeyError("it is for those who write the trait")
    for generic in one["generics"]:
        letter = re.match(r"\w+", generic)[0]
        if letter not in TYPES or TYPES[letter] is None:
            raise KeyError("nobody makes a " + letter)
        choices = [dict(before, **{letter: each}) for before in choices for each in TYPES[letter]]

    made = []
    share = max(4, most // len(choices))
    for kinds in choices:
        lists = []
        item = kinds.get("Self.Item")
        plain = {letter: chosen for letter, chosen in kinds.items() if letter not in ("Self.Item",)}
        for label, kind, default in one["takes"]:
            if item:
                kind = kind.replace("Self.Item", item)
            if "Self." in kind:
                kind = kind.replace("Self.Bits", {"f32": "u32", "f64": "u64"}.get(plain.get("Self"), "u32"))
            kind = without_effects(put(plain, kind))
            values = maker.edges(kind)
            if one["name"] in LONG and re.fullmatch(r"usize|u32", kind):
                values = [value for value in values if len(value) < 8]
            if default:
                values = ["%s: %s" % (label, value) for value in values] + [None]
            lists.append(values)
        whole = 1
        for values in lists:
            whole *= len(values)
        if whole <= share:
            rows = list(itertools.product(*lists))
        else:
            # Each value of each parameter at least once, and then by chance.
            longest = max(len(values) for values in lists)
            shuffled = [maker.chance.sample(values, len(values)) for values in lists]
            rows = [tuple(values[at % len(values)] for values in shuffled) for at in range(longest)][:max(share, 1)]
            rows += [tuple(maker.chance.choice(values) for values in lists) for _ in range(share - len(rows))]
        result = one["result"]
        if item:
            result = result.replace("Self.Item", item)
        result = put(plain, result)
        if "Self." in result:
            result = None
        fails = [part for part in does if part.startswith("Fail[")]
        if result and fails:
            result = "Result[%s, %s]" % (result, fails[0][5:-1])
        for row in dict.fromkeys(rows):
            given = [value for value in row if value is not None]
            if around:
                before, given = ("(%s).%s" % (given[0], one["name"]), given[1:]) if one["takes"] and one["takes"][0][0] == "self" else ("%s.%s" % (plain["Self"], one["name"]), given)
                made.append(("%s(%s)" % (before, ", ".join(given)), result))
            elif owner:
                made.append(("%s.%s(%s)" % (owner, one["name"], ", ".join(given)), result))
            elif where:
                if one["name"] in both.DOTTED or one["module"] == "std/text/regex" and one["takes"][0][0] in ("found", "pattern") and one["name"] != "parse":
                    made.append(("(%s).%s(%s)" % (given[0], one["name"], ", ".join(given[1:])), result))
                else:
                    made.append(("%s.%s(%s)" % (where[0], one["name"], ", ".join(given)), result))
            else:
                raise KeyError("nobody calls functions of `%s`" % one["module"])
    return made


IMPORTS = """import std/core/decimal with Decimal
import std/core/list with List
import std/core/queue with Queue
import std/encoding with DecodeError, Mistake, Number, Value
import std/encoding/base64
import std/encoding/csv with CsvRow
import std/encoding/hex
import std/encoding/json
import std/encoding/toml with EncodeError
import std/encoding/yaml
import std/net/http with Cookie, Header, Request, Response
import std/net/urls with Url, UrlError
import std/observe/log with Field, LogLevel
import std/observe/trace with SpanContext
import std/system/paths
import std/system/uuid with Uuid, UuidError
import std/text/encodings
import std/text/html with Html
import std/text/regex with Match, Regex, RegexError
import std/time with
  AtChange, Date, DatePart, Duration, LocalDateTime, Pattern, Time, TimeError, TimeOfDay, Week, Weekday, Zone, date, pattern
"""


NATIVE_IMPORTS = """import std/crypto with Hash, Key, KeyError
import std/encoding/compress with CompressError, CompressLevel, Format
"""


# The last digits of these can differ between the targets (TYP-47).
CURVES = {"Float." + name for name in "pow exp ln log2 log10 hypot sin cos tan asin acos atan atan2".split()}


def is_near(label, found):
    numbers = [re.search(r"= (-?[\d.]+(?:e-?\d+)?) \| ok$", one) for one in found]
    if label not in CURVES or not all(numbers):
        return False
    one, two = (float(number[1]) for number in numbers)
    return abs(one - two) <= abs(one) * 1e-14 or len(numbers[0][1]) < 14 and abs(one - two) <= abs(one) * 1e-6


def label_of(one):
    owner = (one["around"] or ("", ""))[1] or one["owner"] or OWNERS.get(one["module"], "")
    module = "" if one["module"] == "prelude" else one["module"] + " "
    return "%s%s%s" % (module, owner + "." if owner else "", one["name"])


def main():
    asterion, folder = os.path.abspath(sys.argv[1]), sys.argv[2]
    os.makedirs(folder, exist_ok=True)
    seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
    most = int(sys.argv[4]) if len(sys.argv) > 4 else 24
    only = sys.argv[5] if len(sys.argv) > 5 else None
    maker = Maker(seed)
    left_out = {}
    groups = {True: [], False: []}
    for page in ("4-library.md", "6-pages.md"):
        for one in functions(os.path.join(both.ROOT, "docs", page)):
            label = label_of(one)
            if only and only not in label:
                continue
            try:
                for call, result in calls_of(maker, one, most):
                    groups[one["module"] in NATIVE].append((label, one["comment"], call, result))
            except KeyError as why:
                left_out[label] = why.args[0]
    print("left out:", len(left_out))
    if os.environ.get("LEFT_OUT"):
        for label, why in left_out.items():
            print("  %s: %s" % (label, why))
    bad = 0
    for is_native, made in groups.items():
        for start in range(0, len(made), 4000):
            bad += run(asterion, folder, maker, made[start:start + 4000], ["native"] if is_native else ["native", "browser"])
    print("%d findings" % bad)
    sys.exit(1 if bad else 0)


def run(asterion, folder, maker, made, targets):
    path = os.path.join(folder, "both_test.ast")
    helpers = "".join("fn empty_%s() -> Array[%s] { [] }\n" % pair for pair in sorted(getattr(maker, "empties", {}).items()))
    if "fn empty_u8()" not in helpers:
        helpers += "fn empty_u8() -> Array[u8] { [] }\n"
    before = IMPORTS + (NATIVE_IMPORTS if len(targets) == 1 else "") + "\n" + helpers + "\n"
    first = before.count("\n") + 1
    unfit = {}
    while made:
        with open(path, "w") as file:
            file.write(before)
            for at, (_, _, call, result) in enumerate(made):
                if result and "Never" not in result:
                    file.write('test "c%d" { let given: %s = %s; echo(given) }\n' % (at, result, call))
                else:
                    file.write('test "c%d" { echo(%s) }\n' % (at, call))
        checked = subprocess.run([asterion, "check", "--json", path], capture_output=True, text=True)
        wrong = {}
        for line in checked.stdout.split("\n") + checked.stderr.split("\n"):
            if '"severity":"error"' in line:
                found = json.loads(line)
                wrong.setdefault(found["location"]["line"] - first, found["message"])
        if not wrong:
            if checked.returncode != 0:
                print("cannot be checked:", checked.stdout[-500:], checked.stderr[-500:])
            break
        if min(wrong) < 0:
            print(wrong)
            return 1
        for at, why in wrong.items():
            unfit.setdefault(made[at][0], (made[at][2][:200], why))
        made = [call for at, call in enumerate(made) if at not in wrong]
    for label, (call, why) in unfit.items():
        count = sum(1 for one in made if one[0] == label)
        print("does not compile (%d others do): %s: %s\n    %s" % (count, label, call, why))
    print("%d calls of %d functions" % (len(made), len({one[0] for one in made})))
    ends = [both.results(asterion, target, path, first) for target in targets]
    bad, told = 0, set()
    for at, (label, comment, call, _) in enumerate(made):
        found = [end.get(at, "nothing") for end in ends]
        if len(set(found)) > 1 and not is_near(label, found):
            bad += 1
            if ("different", label) not in told:
                told.add(("different", label))
                print("DIFFERENT %s: %s\n  native:  %s\n  browser: %s" % (label, call[:300], found[0][-300:], found[1][-300:]))
        elif "| failed" in found[0] or found[0] == "nothing":
            if not re.search(r"[Pp]anic|stops the program", comment):
                bad += 1
                why = found[0].split("| failed")[-1][:200]
                if ("panics", label, why[:40]) not in told:
                    told.add(("panics", label, why[:40]))
                    print("PANICS WITHOUT A WORD %s: %s\n  %s" % (label, call[:300], found[0][-300:]))
    return bad


if __name__ == "__main__":
    main()
