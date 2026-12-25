"""URLs, links, and queries by chance, read by the library and by Node, whose `URL` is that of the browsers.

python3 urls.py <asterion> <folder> [seed] [count]
"""
import json
import os
import random
import subprocess
import sys

asterion, folder = sys.argv[1], sys.argv[2]
chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
count = int(sys.argv[4]) if len(sys.argv) > 4 else 4000
os.makedirs(folder, exist_ok=True)

HOSTS = ["a.example", "A.Example", "x", "127.0.0.1", "127.1", "0x7f.1", "0177.0.0.1", "2130706433", "256.0.0.1", "1.2.3", "1.2.3.4.5", "[::1]", "[1:2::0:0:8]", "[::ffff:1.2.3.4]", "[1::2::3]", "a_b", "a..b", "a.", "xn--bcher-kva.de", "a%2eb", "a%zz", "-a-", "1.2.3.09", "0x", "a b", "", "4294967296", "[1:2:3:4:5:6:7:8]", "[fe80::1%25a]"]
STEPS = ["", "a", "b c", "%20", "%2e", ".", "..", "%2E%2e", "%", "%zz", "a;b", "a:b", "@", "\u00e4", "\U0001f600", "a|b", "{x}", "\"", "<", "`", "^", "'", "a\\b", "+", "&=", "%2F", "~", "*", "c.txt"]
QUERIES = ["", "?", "?a=1", "?a=b c", "?%zz", "?a='\"<>", "?\u00e4=1&b", "??", "?a+b=%2B", "?a#b", "?{}|^`"]
FRAGMENTS = ["", "#", "#a b", "#\u00e4", "#\"<>`", "#a#b", "#%20"]


def path():
    return "/".join(chance.choice(STEPS) for _ in range(chance.randint(0, 5)))


def whole():
    scheme = chance.choice(["http://", "https://", "HTTP://", "https:/", "http:", "ws://", "https:\\\\", "http:///"]) if chance.random() < 0.3 else "http://"
    port = chance.choice(["", "", "", ":80", ":443", ":8080", ":", ":0", ":65536", ":08", ":a"])
    slash = chance.choice(["/", "/", "/", "", "\\"])
    return scheme + chance.choice(HOSTS) + port + slash + path() + chance.choice(QUERIES) + chance.choice(FRAGMENTS)


def link():
    pick = chance.random()
    if pick < 0.2:
        return whole()
    start = chance.choice(["", "", "/", "//b.example/", "\\", "/\\c.example/", "./", "../", "?", "#", "//"])
    return start + path() + chance.choice(QUERIES) + chance.choice(FRAGMENTS)


cases = [[whole(), link()] for _ in range(count)]
json.dump(cases, open(os.path.join(folder, "urls.json"), "w"))
open(os.path.join(folder, "urls.ast"), "w").write('''import std/encoding/json
import std/net/urls with Url
import std/system/files with Files

type Read = { text: String, host: String, port: Option[u16], origin: String, query: Array[Array[String]] } deriving (Codec)
type Found = { url: Option[Read], problem: String, joined: Option[String], other: String } deriving (Codec)

fn main() {
  let cases: Array[Array[String]] = json.decode(Files.read_text("urls.json")?)?
  let found = cases.map(fn(one) match Url.parse(one[0]) {
    Err(problem) => Found { url: None, problem: problem.debug(), joined: None, other: "" }
    Ok(url) => {
      let query = url.query().map(fn((name, value)) [name, value])
      let joined = url.join(one[1])
      Found {
        url: Some(Read { text: "${url}", host: url.host(), port: url.port(), origin: url.origin(), query }),
        problem: "",
        joined: joined.map(fn(url) "${url}").ok(),
        other: joined.err().map(fn(problem) problem.debug()).unwrap_or(""),
      }
    }
  })
  Files.write_text("found.json", json.encode(found))?
}
''')
open(os.path.join(folder, "urls.mjs"), "w").write('''import fs from "node:fs";
const read = (text, base) => { try { return new URL(text, base); } catch { return null; } };
const cases = JSON.parse(fs.readFileSync("urls.json"));
fs.writeFileSync("right.json", JSON.stringify(cases.map(([text, link]) => {
  const url = read(text);
  return {
    url: url && { text: url.href, host: url.hostname, port: url.port === "" ? null : Number(url.port), origin: url.origin,
      query: [...url.searchParams] },
    joined: url && (read(link, url)?.href ?? null),
  };
})));
''')
done = subprocess.run([asterion, "run", "urls.ast"], cwd=folder, capture_output=True, text=True)
if done.returncode:
    print(done.stderr[-2000:])
    sys.exit(1)
subprocess.run(["node", "urls.mjs"], cwd=folder, check=True)
found, right = (json.load(open(os.path.join(folder, name))) for name in ("found.json", "right.json"))
# What the library refuses on purpose ([PRG-180], [PRG-181]).
ON_PURPOSE = {"NoScheme", "HasPassword", "BadCharacter"}
wrong, refused = [], 0


def has_letters(theirs):
    """Whether Node wrote letters outside of English in the name of a server in their form for the network."""
    return theirs is not None and "xn--" in theirs["host"].replace("xn--bcher-kva.de", "", 1)


for (text, link), ours, theirs in zip(cases, found, right):
    if ours["url"] is None:
        if ours["problem"] in ON_PURPOSE:
            refused += 1
        elif ours["problem"] == "BadHost" and has_letters(theirs["url"]):
            refused += 1
        elif theirs["url"] is not None:
            wrong.append((text, ours["problem"], theirs["url"]["text"]))
        continue
    if ours["url"] != theirs["url"]:
        wrong.append((text, ours["url"], theirs["url"]))
        continue
    if ours["joined"] is None and ours["other"] in ON_PURPOSE:
        refused += 1
    elif ours["other"] == "BadHost" and "xn--" in (theirs["joined"] or ""):
        refused += 1
    elif ours["joined"] != theirs["joined"]:
        wrong.append((text, link, ours["joined"] or ours["other"], theirs["joined"]))
print(len(cases), "URLs,", refused, "refused on purpose,", len(wrong), "different")
for one in wrong[:14]:
    print("   ", *[repr(part)[:220] for part in one])
sys.exit(1 if wrong or refused == len(cases) else 0)
