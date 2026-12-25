"""A request through a real server and one through `http.answered` and `http.answer` give the same, by chance.

python3 requests.py <asterion> <folder> [seed] [count]
"""
import json
import os
import random
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.realpath(__file__))
asterion, folder = sys.argv[1], sys.argv[2]
chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
count = int(sys.argv[4]) if len(sys.argv) > 4 else 3000
os.makedirs(folder, exist_ok=True)
STEPS = ["a", "b", "b/x", "b/x/c", "all", "all/x/y", "all/", "", "b/%C3%A4", "b/\u00e4", "b/a%2Fb/c", "b/a b", "A", "a/", "none", "b//c", "all/%zz", "all/a;b", "all/a%00b", "b/.."]
QUERIES = ["", "", "?a=1", "?a=b%20c", "?a=b+c&a=2", "?a", "?", "?b=\u00e4", "?a=%zz", "?a=1#x"]
NAMES = ["x-a", "X-B", "x-a", "content-type", "cookie", "x-", "accept"]
VALUES = ["1", "", " a ", "\u00e4", "a, b", "\"q\"", "a\tb", "text/html", "application/json; charset=utf-8", "\U0001f600", "a=1; b=2", "a;b"]
WRONG = ["a\nb", "a\r\nx-c: 1", "a\u0000b", "a\u007f"]
BODIES = ["", "a", "{\"a\": 1}", "\u00e4\n", "x" * 3000]


def headers(names):
    return [{"name": chance.choice(names), "value": chance.choice(VALUES if chance.random() < 0.97 else WRONG)} for _ in range(chance.choice([0, 0, 1, 2, 3]))]


cases = [{
    "method": chance.randrange(7), "path": "/" + chance.choice(STEPS) + chance.choice(QUERIES), "headers": headers(NAMES),
    "body": chance.choice(BODIES),
    "status": chance.choice([200, 200, 200, 201, 204, 205, 206, 301, 302, 304, 400, 404, 418, 500, 503, 599]),
    "answers": headers(["x-a", "X-B", "content-type", "set-cookie", "location", "etag", "vary", "content-encoding" if chance.random() < 0.05 else "x-c"]), "text": chance.choice(BODIES),
} for _ in range(count)]
json.dump(cases, open(os.path.join(folder, "cases.json"), "w"))
shutil.copy(os.path.join(HERE, "requests.ast"), folder)
subprocess.run([asterion, "build", "requests.ast"], cwd=folder, check=True, capture_output=True)
done = subprocess.run(["dist/main", "cases.json"], cwd=folder, capture_output=True, text=True, timeout=300)
if done.returncode:
    print(done.stderr[-3000:])
    sys.exit(1)
real, without = json.load(open(os.path.join(folder, "found.json")))
wrong = [(case, one, two) for case, one, two in zip(cases, real, without) if one != two]
print(count, "requests,", len(wrong), "different")
shown = set()
for case, one, two in wrong:
    at = next((n for n, (a, b) in enumerate(zip(one, two)) if a != b), min(len(one), len(two)))
    kind = (one[:12], two[:12], case["method"] % 7 in (4, 5), case["status"] in (204, 205, 304))
    if kind in shown or len(shown) > 11:
        continue
    shown.add(kind)
    print("  ", json.dumps(case, ensure_ascii=True)[:330])
    print("      server: ", repr(one[max(0, at - 30):at + 110]))
    print("      without:", repr(two[max(0, at - 30):at + 110]))
sys.exit(1 if wrong else 0)
