"""Values by chance, written by the library as YAML, TOML, CSV, and JSON, and read by Ruby and Python.

python3 written.py <asterion> <folder> [seed] [count]
"""
import csv, io, json, os, random, subprocess, sys, tomllib

asterion, folder = sys.argv[1], sys.argv[2]
chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
count = int(sys.argv[4]) if len(sys.argv) > 4 else 800
os.makedirs(folder, exist_ok=True)
WORDS = ["", " ", "a", "yes", "No", "null", "~", "true", "TRUE", "1", "-1", "1.5", "0x1F", "0o7", "1e3", ".5", "1_000", "2024-01-01", "2024-01-01T00:00:00Z", "12:30", "12:30:45", "- a", "a: b", "a:b", "a #b", "#a", "&a", "*a", "!a", "|", ">", "%a", "@a", "`a", "{a", "[a", "a]", "'a'", "\"a\"", "\\", "a\\nb", "a\nb", "a\n", "\na", "a\n\n", " a", "a ", "\ta", "a\t", "a\r\nb", "\r", "\u0085", "\u2028", "\u00a0", "\ufeff", "\u00e4", "\U0001f600", "\u0000", "\u0007", "\u001b[0m", "\u007f", "---", "...", "--- a", "?", "? a", "-", ":", "<<", "=", "a,b", "a;b", "inf", ".inf", "nan", ".NaN", "+1", "0b1", "1__0", "0.1e", "y", "n", "on", "off", "x" * 200, "word " * 40, "a\n  b\n c", "  a\nb", "a\n \nb", "\"", "''", "a'b\"c", "1,5", "=1+1", "\u202e"]


def text():
    if chance.random() < 0.7:
        return chance.choice(WORDS)
    return "".join(chance.choice("ab \n\t:#-'\"\\,[]{}0\u00e4\u2028\r&*!|>%@`=~?.") for _ in range(chance.randint(0, 12)))


def value(depth=0, null=True):
    kind = chance.random()
    if depth > 3 or kind < 0.45:
        return text()
    if kind < 0.55:
        return chance.choice([0, 1, -1, 2**53, 2**63 - 1, -(2**63), 12345])
    if kind < 0.62:
        return chance.choice([0.5, -2.25, 1e21, 1e-7, 1.0, 100.0, 5e-324, 1.7976931348623157e308])
    if kind < 0.68:
        return chance.choice([True, False])
    if kind < 0.72 and null:
        return None
    if kind < 0.86:
        return [value(depth + 1, null) for _ in range(chance.randint(0, 4))]
    return {text(): value(depth + 1, null) for _ in range(chance.randint(0, 4))}


table = [{text(): value(1, False) for _ in range(chance.randint(0, 5))} for _ in range(count)]
values = [value() for _ in range(count)]
width = 4
rows = [[text() for _ in range(width)] for _ in range(count)]
json.dump(values, open(os.path.join(folder, "values.json"), "w"))
json.dump(table, open(os.path.join(folder, "tables.json"), "w"))
json.dump(rows, open(os.path.join(folder, "rows.json"), "w"))
program = '''import std/encoding with Value
import std/encoding/base64
import std/encoding/csv
import std/encoding/json
import std/encoding/toml
import std/encoding/yaml
import std/system/files with Files

type Row = { a: String, b: String, c: String, d: String } deriving (Codec)

fn main() {
  let values: Array[Value] = json.decode(Files.read_text("values.json")?)?
  let tables: Array[Value] = json.decode(Files.read_text("tables.json")?)?
  let rows: Array[Array[String]] = json.decode(Files.read_text("rows.json")?)?
  Files.write_text("yaml.json", json.encode(values.map(fn(one) yaml.encode(one))))?
  Files.write_text("json.json", json.encode(values.map(fn(one) json.encode(one, indent: 3))))?
  Files.write_text("toml.json", json.encode(tables.map(fn(one) toml.encode(one).map_err(fn(error) "${error}").unwrap_or_else(fn(error) "# FAILED ${error}"))))?
  let rows = rows.map(fn(row) Row { a: row[0], b: row[1], c: row[2], d: row[3] })
  Files.write_text("rows.csv", csv.encode(rows))?
  let back: Array[Row] = csv.decode(Files.read_text("rows.csv")?)?
  print_line("csv read again by us: ${json.encode(back) == json.encode(rows)}")
}
'''
open(os.path.join(folder, "write.ast"), "w").write(program)
done = subprocess.run([asterion, "run", "write.ast"], cwd=folder, capture_output=True, text=True)
print(done.stdout, "\n".join(line for line in done.stderr.split("\n") if "error" in line)[:2000])


failed = []


def report(name, wrong):
    failed.extend(wrong)
    print(name, len(wrong), "wrong")
    for one in wrong[:6]:
        print("   ", *[repr(part)[:1500] for part in one])


def has_merge(value):
    """Ruby takes even a name `"<<"` in quotes for the sign that joins two objects."""
    if isinstance(value, dict):
        return "<<" in value or any(map(has_merge, value.values()))
    return isinstance(value, list) and any(map(has_merge, value))


def same(a, b):
    if isinstance(a, float) or isinstance(b, float):
        return type(a) != bool and type(b) != bool and isinstance(a, (int, float)) and isinstance(b, (int, float)) and float(a) == float(b)
    if type(a) != type(b):
        return False
    if isinstance(a, list):
        return len(a) == len(b) and all(map(same, a, b))
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(same(a[key], b[key]) for key in a)
    return a == b


written = json.load(open(os.path.join(folder, "json.json")))
report("json by Python", [(text, right) for text, right in zip(written, values) if not same(json.loads(text), right)])
written = json.load(open(os.path.join(folder, "toml.json")))
wrong = []
for text_, right in zip(written, table):
    try:
        found = tomllib.loads(text_)
        if not same(found, right):
            wrong.append((text_, right, found))
    except Exception as error:
        wrong.append((text_, right, str(error)))
report("toml by tomllib", wrong)
ruby = '''require "yaml"; require "json"; require "date"
texts = JSON.parse(File.read("yaml.json"))
puts JSON.generate(texts.map { |text|
  begin
    {"ok" => YAML.safe_load(text, permitted_classes: [Date, Time, Symbol])}
  rescue => error
    {"error" => error.message}
  end
}, allow_nan: true)
'''
done = subprocess.run(["ruby", "-e", ruby], cwd=folder, capture_output=True, text=True)
if done.returncode:
    print(done.stderr[:500])
else:
    found = json.loads(done.stdout)
    texts = json.load(open(os.path.join(folder, "yaml.json")))
    report("yaml by Ruby", [(text_, right, one) for text_, right, one in zip(texts, values, found) if not has_merge(right) and ("error" in one or not same(one["ok"], right))])
back = list(csv.reader(io.StringIO(open(os.path.join(folder, "rows.csv"), newline="").read(), newline=""), strict=True))
report("csv by Python", [(a, b) for a, b in zip(back[1:], rows) if a != b] + ([("length", len(back))] if len(back) != count + 1 else []))
sys.exit(1 if failed or not written else 0)
