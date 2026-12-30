"""Hostile values by chance in templates of HTML by chance, read by the parser of Python: a value is only ever a text or
the value of its attribute, whatever is in it, and an address never leads to code.

python3 templates.py <asterion> <folder> [seed] [count]
"""
import html.parser
import json
import os
import random
import re
import subprocess
import sys

asterion, folder = sys.argv[1], sys.argv[2]
chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
count = int(sys.argv[4]) if len(sys.argv) > 4 else 6000
os.makedirs(folder, exist_ok=True)
PARTS = ["<", ">", "\"", "'", "&", "&lt;", "&#60;", "</script>", "<script>", "<img src=x onerror=a>", "-->", "<!--", "]]>", "`", "=", " ", "\n", "\t", "\u0000", "\u2028", "javascript:", "JaVaScRiPt:", "java\tscript:", " \u0001javascript:", "data:text/html,", "vbscript:", "//evil.example", "https://a.example/?a=1&b=2", "mailto:a@b", "tel:1", "a", "\u00e4", "\U0001f600", "</textarea>", "</title>", "onclick=a", "&quot;", "&apos;", "\\", "%3c", "&#x6a;avascript:", "\ufeff", "/a:b", "a/b", "?x:y", "#x:y", ";", "url(a)", "expression(a)"]
TAGS = ["p", "div", "td", "textarea", "title", "option", "a", "svg", "b"]
PLAIN = ["title", "class", "value", "data-x", "alt", "aria-label", "ID", "placeholder", "content", "cite", "background", "ping"]
ADDRESSES = ["href", "HREF", "src", "action", "formaction", "xlink:href", "poster", "data"]


def value():
    return "".join(chance.choice(PARTS) for _ in range(chance.randint(0, 5)))


def template():
    """The texts between the values, and for each value its attribute, or None for a text."""
    texts, places, open_ = [""], [], []

    def more(text):
        texts[-1] += text

    def hole(place):
        places.append(place)
        texts.append("")

    for _ in range(chance.randint(1, 5)):
        tag = chance.choice(TAGS)
        more("<" + tag)
        for name in chance.sample(PLAIN + ADDRESSES, chance.randint(0, 3)):
            quote = chance.choice("\"'")
            more(chance.choice([" ", "\n ", "  "]) + name + chance.choice(["=", " = ", "="]) + quote)
            before = chance.choice(["", "", "", "/a/", "https://a.example/", "?q="]) if name in ADDRESSES else chance.choice(["", "x "])
            more(before)
            hole((name.lower(), before))
            more(chance.choice(["", "", "z"]) + quote)
        more(chance.choice(["", " ", " hidden", " a=b"]) + ">")
        more(chance.choice(["", "t ", "a < b ", "<!-- c -->"]))
        hole(None)
        more("</%s>" % tag)
    return texts, places


class Reader(html.parser.HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.shape, self.values, self.text = [], [], ""

    def end_text(self):
        self.shape.append("text")
        self.values.append(self.text)
        self.text = ""

    def handle_starttag(self, tag, attributes):
        self.end_text()
        self.shape.append((tag, tuple(name for name, _ in attributes)))
        self.values.append([value for _, value in attributes])

    def handle_endtag(self, tag):
        self.end_text()
        self.shape.append("/" + tag)
        self.values.append(None)

    def handle_data(self, data):
        self.text += data

    def handle_comment(self, data):
        self.end_text()
        self.shape.append("comment " + data)
        self.values.append(None)

    def unknown_decl(self, data):
        self.shape.append("declaration")

    handle_decl = handle_pi = unknown_decl


def read(text):
    reader = Reader()
    reader.feed(text)
    reader.close()
    reader.end_text()
    return reader


cases = []
for _ in range(count):
    texts, places = template()
    cases.append([texts, [value() for _ in places], places])
json.dump([[texts, values] for texts, values, _ in cases], open(os.path.join(folder, "templates.json"), "w"))
open(os.path.join(folder, "templates.ast"), "w").write('''import std/encoding/json
import std/system/files (Files)
import std/text/html (ToHtml)

fn main() {
  let cases: Array[Array[Array[String]]] = json.decode(Files.read_text("templates.json")?)?
  let made = cases.map(fn(one) "${html.html(one[0], one[1].map(fn(value) value.to_html()))}")
  Files.write_text("made.json", json.encode(made))?
}
''')
done = subprocess.run([asterion, "run", "templates.ast"], cwd=folder, capture_output=True, text=True)
if done.returncode:
    print(done.stderr[-2000:])
    sys.exit(1)
made = json.load(open(os.path.join(folder, "made.json")))
wrong = []
for (texts, values, places), text in zip(cases, made):
    plain = "".join(part + "x" for part in texts[:-1]) + texts[-1]
    one, two = read(text), read(plain)
    if one.shape != two.shape:
        wrong.append(("another shape", texts, values, text))
        continue
    # Which address a browser would see: it leaves out control characters around it, and tabs and line ends inside.
    for kind, attributes in zip(one.shape, one.values):
        for name, found in zip(kind[1], attributes) if isinstance(kind, tuple) else []:
            if name not in map(str.lower, ADDRESSES):
                continue
            address = re.sub(r"[\t\n\r]", "", (found or "").strip("".join(map(chr, range(33)))))
            if re.match(r"(?i)(javascript|vbscript|data):", address):
                wrong.append(("an address of code", texts, values, text))
    # Each value is there as it was given, or an address was replaced.
    seen = "\x01".join(part if isinstance(part, str) else "\x01".join(item or "" for item in part) for part in one.values if part is not None)
    for value_, place in zip(values, places):
        kept = value_.replace("\r\n", "\n")
        if kept.replace("\u0000", "") not in seen.replace("\u0000", "") and not (place and place[0] in map(str.lower, ADDRESSES) and "about:invalid" in seen):
            wrong.append(("a value is lost", value_, place, text))
print(len(cases), "templates,", len(wrong), "wrong")
for one in wrong[:8]:
    print("   ", *[repr(part)[:260] for part in one])
sys.exit(1 if wrong else 0)
