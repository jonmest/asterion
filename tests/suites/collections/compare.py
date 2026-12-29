"""Compares our arrays, maps, sets, and texts with those of Python, by scripts by chance.

python3 compare.py [count] [seed] [target]    after `cargo test -p asterion-cli library::suites::collections`

The harness in Rust does the same against the standard library of Rust. Two models that were written
apart find a mistake in one of them. This one says what the scripts of `ours.ast` mean once more.
"""

import collections
import functools
import pathlib
import random
import subprocess
import sys

BUILT = pathlib.Path(__file__).resolve().parents[3] / "compiler/target/tmp"
CHARACTERS = ["a", "a", "b", "B", "7", "f", " ", " ", "\n", "\r\n", "\t", "\r", "/", "é", "ß", "İ", "Σ",
              "😀", "\u00a0", "\u2003", "\u200b", "e\u0301"]
# `isspace` and `strip` of Python also take the four separators from U+001C, which Unicode does not.
SPACE = "\t\n\v\f\r \x85\xa0\u1680" + "".join(map(chr, range(0x2000, 0x200b))) + "\u2028\u2029\u202f\u205f\u3000"


class Some(collections.namedtuple("Some", "value")):
    pass


def debug(item):
    """A value as `Debug` of ours writes it."""
    if item is None:
        return "None"
    if isinstance(item, bool):
        return "true" if item else "false"
    if isinstance(item, Some):
        return f"Some({debug(item.value)})"
    if isinstance(item, tuple):
        return "(" + ", ".join(map(debug, item)) + ")"
    if isinstance(item, list):
        return "[" + ", ".join(map(debug, item)) + "]"
    return str(item)


def first(items):
    return next((Some(item) for item in items), None)


def order(one, other):
    return "Less" if one < other else "Greater" if one > other else "Equal"


def total(numbers):
    return functools.reduce(lambda all, number: (all * 31 + number) % 1000003, numbers, 0)


def arrays(steps):
    items, others, kept, queue = [], [], [], collections.deque()
    for name, one, two, _ in steps:
        size, answer = len(items), None
        fits = lambda item: item % 7 == one % 7
        place = next((at for at, item in enumerate(items) if fits(item)), None)
        groups = {key: [item for item in items if item % 4 == key] for key in sorted({item % 4 for item in items})}
        match name:
            case "keep": kept = items
            case "kept": answer = debug(kept)
            case "swap": items, others = others, items
            case "push": items = items + [one]
            case "grow": items = items + list(range(one))
            case "set" | "assign": items = [two if size and at == one % size else item for at, item in enumerate(items)]
            case "insert": items = items[:one % (size + 1)] + [two] + items[one % (size + 1):]
            case "remove": items = [item for at, item in enumerate(items) if at != one % size]
            case "concat": items = items + others
            case "reverse": items = items[::-1]
            case "take": items = items[:one]
            case "skip": items = items[one:]
            case "take_last": items = items[max(size - one, 0):]
            case "skip_last": items = items[:max(size - one, 0)]
            case "slice": items = items[min(one, two):two]
            case "sort": items = sorted(items)
            case "sort down": items = sorted(items, reverse=True)
            case "sort_by": items = sorted(items, key=lambda item: item % 7)
            case "sort_by down": items = sorted(items, key=lambda item: item % 7, reverse=True)
            case "sort_by text": items = sorted(items, key=str)
            case "sort_with": items = sorted(items, key=lambda item: (-(item % 5), item))
            case "distinct": items = list(dict.fromkeys(items))
            case "distinct_by":
                found = {}
                for item in items:
                    found.setdefault(item % 9, item)
                items = list(found.values())
            case "enqueue" | "dequeue":
                taken = ""
                if name == "enqueue":
                    queue.append(one)
                elif queue:
                    taken = f"{queue.popleft()} "
                answer = f"{taken}{len(queue)} {debug(list(queue))}"
            case "ends": answer = debug((size, not items, first(items), first(items[::-1])))
            case "get": answer = debug(first(items[one:]))
            case "contains":
                answer = debug((one in items, None if place is None else Some(place), first(filter(fits, items))))
            case "conditions": answer = debug((any(map(fits, items)), all(map(fits, items)), sum(map(fits, items))))
            case "smallest":
                ends = [Some(end(items, key=key)) if items else None
                        for key in (int, lambda item: item % 5) for end in (min, max)]
                answer = debug((ends[0], ends[1], (ends[2], ends[3])))
            case "sum":
                answer = debug((sum(items), functools.reduce(lambda all, item: (all * 3 + item) % 1000003, items, one)))
            case "map": answer = debug(([item * 2 for item in items], list(filter(fits, items))))
            case "filter_map":
                halves = [item // 2 for item in items if item % 2 == 0]
                answer = debug((halves, first(halves)))
            case "flat_map": answer = debug([each for item in items for each in (item, -item)])
            case "partition": answer = debug((list(filter(fits, items)), [item for item in items if not fits(item)]))
            case "while":
                cut = size if place is None else place
                answer = debug((items[:cut], items[cut:]))
            case "zip": answer = debug((list(zip(items, others)), list(enumerate(others))))
            case "group_by": answer = debug(list(groups.items()))
            case "count_by":
                answer = debug(([(key, len(all)) for key, all in groups.items()],
                                [(key, all[-1]) for key, all in groups.items()]))
            case "chunks": answer = debug(([items[at:at + one + 1] for at in range(0, size, one + 1)], True))
            case "windows": answer = debug([items[at:at + one + 1] for at in range(size - one)])
            case "join": answer = "--".join(map(str, items))
            case "order": answer = f"({debug(items == others)}, {order(items, others)})"
            case "repeat": answer = debug([one] * (one % 50))
        yield debug(items) if answer is None else answer


def maps(steps, key, mark):
    here, other, kept = {}, {}, {}

    def shown(entries):
        all = 0
        for name in sorted(entries):
            all = (all * 31 + mark(name) * 7 + entries[name]) % 1000003
        return f"{len(entries)} {all}"

    for name, one, two, three in steps:
        here, answer = dict(here), None
        keys = [key((one + at * two) % 5003) for at in range(three)]
        match name:
            case "keep": kept = here
            case "kept": answer = shown(kept)
            case "swap": here, other = other, here
            case "clear": here = {}
            case "insert": here[key(one)] = two
            case "remove": here.pop(key(one), None)
            case "insert_with": here[key(one)] = (here[key(one)] * 3 + two) % 1009 if key(one) in here else two
            case "update": here[key(one)] = (here.get(key(one), two) * 5 + 1) % 1009
            case "fill": here.update((name, at) for at, name in enumerate(keys))
            case "drain":
                for each in keys:
                    here.pop(each, None)
            case "merge" | "again": here.update(other)
            case "merge_with":
                here.update({each: (here[each] * 7 + value) % 1009 if each in here else value
                             for each, value in other.items()})
            case "filter": here = {each: value for each, value in here.items() if value % 3 != one % 3}
            case "map_values": here = {each: (value + one) % 1009 for each, value in here.items()}
            case "get":
                found = Some(here[key(one)]) if key(one) in here else None
                answer = debug((found, here.get(key(two), -1), key(three) in here))
            case "ends":
                entries = [(mark(each), here[each]) for each in sorted(here)]
                answer = debug((not here, first(entries), first(entries[::-1])))
            case "lists":
                marks, values = [mark(each) for each in sorted(here)], [here[each] for each in sorted(here)]
                answer = debug((len(here), total(marks), total(values), one in values))
            case "order": answer = f"({debug(here == other)}, {order(sorted(here), sorted(other))})"
        yield shown(here) if answer is None else answer


def sets(steps):
    here, other, kept = frozenset(), frozenset(), frozenset()
    shown = lambda items: f"{len(items)} {debug(sorted(items))}"
    for name, one, two, three in steps:
        items, answer = {(one + at * two) % 503 for at in range(three)}, None
        match name:
            case "keep": kept = here
            case "kept": answer = shown(kept)
            case "swap": here, other = other, here
            case "insert": here = here | {one}
            case "remove": here = here - {one}
            case "fill": here = here | items
            case "drain": here = here - items
            case "union": here = here | other
            case "intersection": here = here & other
            case "difference": here = here - other
            case "filter": here = frozenset(item for item in here if item % 3 != one % 3)
            case "again": here = frozenset(item // 2 for item in here)
            case "ask":
                ends = first(sorted(here)), first(sorted(here)[::-1]), one in here, not here
                answer = debug((ends, here <= other, other <= here, here.isdisjoint(other)))
            case "order": answer = f"({debug(here == other)}, {order(sorted(here), sorted(other))})"
        yield shown(here) if answer is None else answer


def about(character):
    ascii = character.isascii()
    kinds = character in "0123456789", character.isalpha(), ascii and character.isalpha(), character in SPACE
    one = lambda other: other if len(other) == 1 else character
    digit = int(character, 16) if character in "0123456789abcdefABCDEF" else ""
    return (f"{ord(character)}:{''.join('01'[kind] for kind in kinds)}"
            f"{one(character.upper())}{one(character.lower())}{digit}true")


def texts(steps):
    text, kept = "", ""
    pieces = "\x03".join
    for name, part, new in steps:
        count, answer = int(part) if part.isascii() and part.isdigit() else 0, None
        match name:
            case "keep": kept = text
            case "kept": answer = kept
            case "is": text = part
            case "append": text = text + part
            case "append twice": text = text + part + text
            case "prepend": text = part + text
            case "trim": text = text.strip(SPACE)
            case "trim_start": text = text.lstrip(SPACE)
            case "trim_end": text = text.rstrip(SPACE)
            case "take": text = text[:count]
            case "skip": text = text[count:]
            case "replace": text = text.replace(part, new)
            case "repeat": text = text * count
            case "pad_start": text = text.rjust(count, "😀")
            case "pad_end": text = text.ljust(count)
            case "to_upper": text = text.upper()
            case "to_lower": text = text.lower()
            case "backwards": text = text[::-1]
            case "sizes": answer = debug((len(text.encode()), len(text), not text, not text.strip(SPACE)))
            case "contains":
                ends = text.startswith(part), text.endswith(part)
                answer = f"{debug((part in text, ends, text == part))[:-1]}, {order(text, part)})"
            case "strip":
                answer = pieces([text[len(part):] if text.startswith(part) else "-",
                                 text[:len(text) - len(part)] if text.endswith(part) else "-"])
            case "split": answer = pieces(text.split(part))
            case "split_once": answer = pieces(text.split(part, 1)) if part in text else "none"
            case "split_last": answer = pieces(text.rsplit(part, 1)) if part in text else "none"
            case "lines":
                lines = text.split("\n")
                ended = [line.removesuffix("\r") for line in lines[:-1]]
                answer = pieces(ended + ([lines[-1]] if lines[-1] else []))
            case "words": answer = pieces("".join(" " if each in SPACE else each for each in text).split())
            case "bytes":
                left = text.encode()[count:]
                try:
                    again = left.decode()
                except UnicodeDecodeError:
                    again = "none"
                answer = f"{debug(list(left))} {again}"
            case "chars": answer = " ".join(map(about, text))
        yield text if answer is None else answer


ARRAYS = ("keep kept swap push push push grow grow set assign insert insert remove remove concat reverse take skip "
          "take_last skip_last slice sort sort_down sort_by sort_by_down sort_by_text sort_with distinct distinct_by "
          "enqueue enqueue dequeue ends get contains conditions smallest sum map filter_map flat_map partition while zip "
          "group_by count_by chunks windows join order repeat").split()
WITH_SPACE = {"sort_down": "sort down", "sort_by_down": "sort_by down", "sort_by_text": "sort_by text",
              "append_twice": "append twice"}
MAPS = ("keep kept kept swap clear insert insert insert remove remove insert_with update update fill fill fill drain "
        "drain merge merge_with filter map_values again get get ends lists order").split()
SETS = ("keep kept swap insert insert remove fill fill drain union intersection difference filter again ask ask "
        "order").split()
TEXTS = ("keep kept is append append append append append_twice prepend trim trim_start trim_end take skip replace "
         "replace repeat pad_start pad_end to_upper to_lower backwards sizes contains contains strip split split "
         "split_once split_last lines words bytes chars").split()


def script(chance, kind):
    text = lambda least, most: "".join(chance.choice(CHARACTERS) for _ in range(chance.randint(least, most)))
    names = {"arrays": ARRAYS, "sets": SETS, "texts": TEXTS}.get(kind, MAPS)
    for _ in range(chance.randint(1, 40)):
        name = chance.choice(names)
        name = WITH_SPACE.get(name, name)
        most = {"arrays": 40, "sets": 80}.get(kind, 200)
        if kind == "texts":
            if name in ("take", "skip", "pad_start", "pad_end", "bytes", "repeat"):
                yield name, str(chance.randrange(4 if name == "repeat" else 20)), ""
            elif name in ("is", "append", "append twice", "prepend"):
                yield name, text(0, 12), ""
            else:
                yield name, text(1, 2), text(0, 2)
        elif kind.startswith("maps") and name in ("fill", "drain"):
            yield name, chance.randrange(5003), chance.choice([1, 1, 7, 387, 5002]), chance.choice([5, 33, 70, 300, 1500])
        else:
            two = chance.choice([1, 5, 77]) if kind == "sets" else chance.randrange(most)
            yield name, chance.randrange(most), two, chance.randrange(most)


KINDS = {
    "arrays": arrays,
    "maps of numbers": lambda steps: maps(steps, int, int),
    "maps of texts": lambda steps: maps(steps, lambda number: f"{number % 7}é{number}", lambda key: int(key.split("é")[1])),
    "sets": sets,
    "texts": texts,
}


def main(count="2000", seed="1", target="native"):
    chance = random.Random(int(seed))
    scripts = [(kind, list(script(chance, kind))) for kind in KINDS for _ in range(int(count))]
    encoded = lambda field: field.encode().hex() or "-"
    line = lambda kind, steps: " ".join(map(encoded, [kind] + ["\x01".join(map(str, step)) for step in steps]))
    program = BUILT / f"suite_collections_{target}/dist"
    command = [program / "main"] if target == "native" else ["node", program / "main.js"]
    lines = "\n".join(line(*script) for script in scripts) + "\n"
    given = subprocess.run(command, input=lines.encode(), capture_output=True, check=True).stdout.decode()
    wrong = 0
    for (kind, steps), answer in zip(scripts, given.split("\n"), strict=False):
        answer = answer[3:].replace("\\\\", "\0").replace("\\n", "\n").replace("\\r", "\r").replace("\0", "\\")
        for step, right, ours in zip(steps, KINDS[kind](steps), answer.split("\x02")):
            if right != ours:
                wrong += 1
                if wrong < 15:
                    print(f"{kind}: {step}\n    right {right[:150]!r}\n    ours  {ours[:150]!r}")
                break
    print(f"{len(scripts)} scripts on {target}, {given.count(chr(10))} answers, {wrong} differ")


main(*sys.argv[1:])
