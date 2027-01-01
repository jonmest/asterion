"""Shows the values of a program written in Asterion, for gdb and for lldb (PRG-76).

A value is one word: a number, or the address of an object. The type of a variable says how to read
the word (`asterion-codegen-native/src/debug/types.rs`), and an object says itself what kind it is
and how long (`asterion-abi/src/layout.rs`).

`host` is the debugger. It has `read(address, size)`, which gives bytes of the program, `kind(type)`,
which describes a type of its own, and `function(address)`, which gives the name of a function and
its place in the code.
"""

import itertools
import json
import struct

host = None

# What a list, a text, or a value in a value shows at most, and in a list of calls.
MOST_ELEMENTS, MOST_BYTES, MOST_DEPTH = 100, 2000, 6
IN_CALLS = 3, 60, 2

# Where the parts of an object are, and its kinds.
SHAPE, LENGTH, FIELDS, ELEMENTS, TEXT_BYTES = 8, 16, 8, 24, 24
RECORD, CLOSURE, TEXT, NUMBERS, OBJECTS, NATIVE = range(1, 7)


class Missing(Exception):
    """There is no memory at an address."""


class Kind:
    """What the values of a type are: its `name`, its `form`, and what belongs to the form."""

    def __init__(self, name, form, **more):
        self.name, self.form = name, form
        self.__dict__.update(more)


def show_in_call(ty, word):
    """The text of an argument in a list of calls, where only the start of a large value helps."""
    global MOST_ELEMENTS, MOST_BYTES, MOST_DEPTH
    usual = MOST_ELEMENTS, MOST_BYTES, MOST_DEPTH
    MOST_ELEMENTS, MOST_BYTES, MOST_DEPTH = IN_CALLS
    try:
        return show(ty, word)
    finally:
        MOST_ELEMENTS, MOST_BYTES, MOST_DEPTH = usual


def word_at(address):
    return int.from_bytes(host.read(address, 8), "little")


def object_at(address):
    """The kind, the number of the variant, and the count of the fields of an object."""
    header = word_at(address)
    kind = header & 7
    if kind == 7:
        shape = word_at(address - 8)
        kind, tag, fields = shape & 0xFF, shape >> 16 & 0xFFFF, shape >> 32
    elif kind in (RECORD, CLOSURE, NATIVE):
        tag, fields = header >> 3 & 0xFFFF, header >> 19 & 0x1FF
    elif kind in (TEXT, NUMBERS, OBJECTS):
        shape = word_at(address + SHAPE)
        kind, tag, fields = shape & 0xFF, shape >> 16 & 0xFFFF, shape >> 32
    else:
        raise Missing()
    if not RECORD <= kind <= NATIVE:
        raise Missing()
    return kind, tag, fields


def flat_option(kind):
    """The payload type of an `Option` of an object, and its `Some` variant, or None if it is not one."""
    if kind.form != "variants" or not kind.name.startswith("Option["):
        return None
    some = none = None
    for name, fields in kind.variants():
        if name == "Some" and len(fields) == 1:
            some = fields[0]
        elif name == "None" and not fields:
            none = True
    if some is None or not none:
        return None
    payload = some[1]
    if is_object_pointer(host.kind(payload)):
        return payload, some[0]
    return None


def is_object_pointer(kind):
    """Whether a kind is always an address of an object, and neither a number nor an absent option."""
    while kind.form == "wrapper":
        kind = host.kind(kind.inner)
    if kind.form in ("text", "array", "record", "function"):
        return True
    if kind.form == "variants":
        return flat_option(kind) is None
    return False


def show(ty, word, depth=0):
    """The text of a value, as Asterion writes it."""
    kind = host.kind(ty)
    if kind.form == "number":
        return number(kind, word)
    if kind.form == "unit":
        return "()"
    if kind.form == "unknown":
        return guess(word, depth)
    if kind.form == "wrapper":
        if is_native(word):
            return f"a {plain_name(kind.name)}"
        inner = show(kind.inner, word, depth + 1)
        for of_set, of_map in (("Set", "Map"), ("SortedSet", "SortedMap")):
            if kind.name.startswith(f"{of_set}[") and inner.startswith(f"{of_map} {{"):
                return of_set + inner[len(of_map):].replace(": ()", "")
        return f"{plain_name(kind.name)}({inner})"
    option = flat_option(kind)
    if option is not None:
        if word == 0:
            return "None"
        return f"Some({show(option[0], word, depth + 1)})"
    if word == 0:
        return "no value yet"
    try:
        return show_object(kind, word, depth)
    except Missing:
        return f"no {kind.name} at {word:#x}"


def is_native(word):
    """Whether a word is the address of an object of the runtime library, such as a task."""
    try:
        return word >= 4096 and word % 8 == 0 and object_at(word)[0] == NATIVE
    except Missing:
        return False


def show_object(kind, address, depth):
    found, tag, _ = object_at(address)
    if found == NATIVE:
        return f"a {plain_name(kind.name)}"
    if kind.form == "function":
        return function_name(word_at(address + FIELDS))
    if kind.form == "text":
        return text_at(address)
    if depth > MOST_DEPTH:
        return "..."
    if kind.form == "array":
        words, more = elements_at(address)
        shown = [show(kind.element, word, depth + 1) for word in words]
        return f"[{', '.join(shown + more)}]"
    if is_map(kind):
        name = plain_name(kind.name)
        if is_loop(kind, address):
            return f"a loop over a {name}"
        shown = [f"{show(k, key, depth + 1)}: {show(v, value, depth + 1)}"
                 for k, key, v, value in entries(kind, address)]
        return f"{name} {{ {', '.join(shown)} }}" if shown else f"{name} {{}}"
    if kind.form == "variants":
        if kind.name.startswith("List["):
            return show_list(kind, address, depth)
        name, fields = kind.variants()[tag]
        return show_fields(name, fields, address, depth)
    name = "" if kind.name.startswith("(") else plain_name(kind.name)
    return show_fields(name, kind.fields(), address, depth)


def show_fields(name, fields, address, depth):
    shown = [(field, show(ty, word_at(address + place), depth + 1)) for field, ty, place in fields]
    if not shown:
        return name
    if shown[0][0].isdigit():
        return f"{name}({', '.join(text for _, text in shown)})"
    return f"{name} {{ {', '.join(f'{field}: {text}' for field, text in shown)} }}"


def show_list(kind, address, depth):
    """A list as `[a, b]`, whose links are `Link(first, rest)`."""
    shown = []
    while object_at(address)[1] == 1:
        if len(shown) == MOST_ELEMENTS:
            shown.append("...")
            break
        (_, ty, first), (_, _, rest) = kind.variants()[1][1]
        shown.append(show(ty, word_at(address + first), depth + 1))
        address = word_at(address + rest)
    return f"[{', '.join(shown)}]"


def is_map(kind):
    return kind.form == "record" and plain_name(kind.name) in ("Map", "SortedMap") \
        and [field[0] for field in kind.fields()] == ["root", "count"]


def is_loop(kind, address):
    """Whether the object is not the map but what a loop over a `Map` holds, which has the type of the map
    (`stretches.rs`). The record of a map has five fields, and this has more."""
    return plain_name(kind.name) == "Map" and object_at(address)[2] > 5


def entries(kind, address):
    """The entries of a map in the order of their keys, at most as many as are shown."""
    (_, root, place), _ = kind.fields()
    root = host.kind(root)
    # The root of a `SortedMap` is a node with arrays in all its variants. That of a `Map` is declared as
    # the arrays with its entries, and only the runtime library knows its nodes (`hashed.rs`).
    arrays = root.variants()[0][1] if root.form == "variants" else root.fields()
    key, value = (host.kind(ty).element for _, ty, _ in arrays[:2])
    at = word_at(address + place)
    if root.form == "variants":
        found = entries_in_order(at)
    else:
        found = entries_by_hash(at, key)
    for key_word, value_word in itertools.islice(found, MOST_ELEMENTS):
        yield key, key_word, value, value_word


def entries_in_order(node):
    """Those of the tree of a `SortedMap`: a leaf has its keys and their values, and a branch its children
    after a key of each."""
    waiting = [node]
    while waiting:
        node = waiting.pop()
        first, second = (elements_at(word_at(node + FIELDS + 8 * at))[0] for at in range(2))
        if object_at(node)[1] == 0:
            yield from zip(first, second)
        else:
            waiting.extend(reversed(second))


def entries_by_hash(node, key):
    """Those of the tree of a `Map`, which are sorted here. After them come those whose order only the
    program knows."""
    found, in_order, waiting = [], [], [node]
    while waiting:
        node = waiting.pop()
        _, tag, _ = object_at(node)
        field = lambda at: word_at(node + FIELDS + 8 * at)
        if tag >> 12 == 2:
            waiting.append(field(0))
            in_order = entries_in_order(field(1))
        elif tag >> 12 == 1:
            waiting.extend(field(2 + at) for at in range(tag & 31))
        else:
            # A leaf, or that of a small map. An entry is a key, its value, and its hash.
            has_values = tag >> 10 & 1
            each = 1 + has_values + (tag >> 11 & 1)
            for at in range(2, 2 + (tag & 31) * each, each):
                found.append((field(at), field(at + 1) if has_values else 0))
            if tag >> 12 == 3:
                # A small map keeps them in their order.
                return found
    found.sort(key=lambda entry: place_in_order(key, entry[0], 0))
    return itertools.chain(found, in_order)


def place_in_order(ty, word, depth):
    """Something that Python orders as `deriving (Ord)` orders the values of a type."""
    kind = host.kind(ty)
    if depth > MOST_DEPTH or kind.form in ("unit", "function"):
        return ()
    if kind.form == "wrapper":
        return place_in_order(kind.inner, word, depth)
    if kind.form == "number":
        data = word.to_bytes(8, "little")
        if kind.encoding == "float":
            number = struct.unpack("<d", data)[0] if kind.size == 8 else struct.unpack("<f", data[:4])[0]
            return (number != number, 0 if number != number else number)
        return int.from_bytes(data, "little", signed=kind.encoding == "signed")
    if kind.form == "text":
        return host.read(word + TEXT_BYTES, min(word_at(word + LENGTH), MOST_BYTES))
    if kind.form == "array":
        return [place_in_order(kind.element, item, depth + 1) for item in elements_at(word)[0]]
    option = flat_option(kind)
    if option is not None:
        if word == 0:
            return (1, [])
        return (0, [place_in_order(option[0], word, depth + 1)])
    if kind.form not in ("record", "variants"):
        return word
    tag = object_at(word)[1]
    fields = kind.fields() if kind.form == "record" else kind.variants()[tag][1]
    return (tag, [place_in_order(ty, word_at(word + place), depth + 1) for _, ty, place in fields])


def elements_at(address):
    """The words of an array, and `...` if there are more than are shown."""
    length = word_at(address + LENGTH)
    count = min(length, MOST_ELEMENTS)
    words = struct.unpack(f"<{count}Q", host.read(word_at(address + ELEMENTS), count * 8))
    return words, [f"... {length - count} more"] if length > count else []


def text_at(address):
    length = word_at(address + LENGTH)
    count = min(length, MOST_BYTES)
    text = host.read(address + TEXT_BYTES, count).decode("utf-8", "replace")
    return json.dumps(text, ensure_ascii=False) + ("..." if length > count else "")


def guess(word, depth):
    """A value whose type only the caller of a generic function knows. An object says what it is,
    without the names of its fields, and everything else is shown as a whole number."""
    number = word - (1 << 64) if word >> 63 else word
    if word < 4096 or word % 8 or depth > MOST_DEPTH:
        return str(number)
    try:
        kind, tag, fields = object_at(word)
        if kind == TEXT:
            return text_at(word)
        if kind == CLOSURE:
            return function_name(word_at(word + FIELDS))
        if kind == NATIVE or fields > 64 and kind == RECORD:
            return str(number)
        if kind == RECORD:
            words = [word_at(word + FIELDS + 8 * field) for field in range(fields)]
            name = f"variant {tag} " if tag else ""
            return f"{name}({', '.join(guess(word, depth + 1) for word in words)})"
        words, more = elements_at(word)
        return f"[{', '.join([guess(word, depth + 1) for word in words] + more)}]"
    except Missing:
        return str(number)


def number(kind, word):
    data = word.to_bytes(8, "little")
    if kind.encoding == "float":
        if kind.size == 8:
            return repr(struct.unpack("<d", data)[0])
        value = struct.unpack("<f", data[:4])[0]
        shortest = (float(f"{value:.{digits}g}") for digits in range(1, 10))
        return repr(next((text for text in shortest if struct.pack("<f", text) == data[:4]), value))
    if kind.encoding == "bool":
        return "true" if word & 1 else "false"
    if kind.encoding == "character":
        return f"'{chr(word & 0x1FFFFF)}'" if word < 0x110000 else "no character"
    return str(int.from_bytes(data, "little", signed=kind.encoding == "signed"))


def function_name(address):
    name, place = host.function(address)
    return f"{name} ({place})" if place else name or f"the function at {address:#x}"


def plain_name(name):
    """`Order` for `Order[i32]`."""
    return name.split("[")[0]


def parts(ty, word):
    """What an editor shows when a person opens a value: names, types, and words."""
    kind = host.kind(ty)
    while kind.form == "wrapper":
        kind = host.kind(kind.inner)
    option = flat_option(kind)
    if option is not None:
        return [(option[1], option[0], word)] if word else []
    try:
        if not word or kind.form not in ("array", "record", "variants"):
            return []
        _, tag, _ = object_at(word)
        if kind.form == "array":
            words, _ = elements_at(word)
            return [(f"[{at}]", kind.element, word) for at, word in enumerate(words)]
        if is_map(kind):
            if is_loop(kind, word):
                return []
            return [(show(k, key), v, value) for k, key, v, value in entries(kind, word)]
        fields = kind.fields() if kind.form == "record" else kind.variants()[tag][1]
        return [(name, ty, word_at(word + place)) for name, ty, place in fields]
    except Missing:
        return []


def object_kind(name, is_union, fields, target_of):
    """The kind of a type that is the address of an object, from the structure of that. `fields`
    gives the fields of a structure, and `target_of` the type of the elements of one."""
    if is_union:
        return Kind(name, "variants", variants=lambda: [(name, fields(ty)) for name, ty, _ in fields()])
    found = fields()
    if len(found) == 2 and found[0][2] == LENGTH:
        if found[1][0] == "bytes":
            return Kind(name, "text")
        return Kind(name, "array", element=target_of(found[1][1]))
    if name.startswith("fn(") and [field[0] for field in found] == ["code"]:
        return Kind(name, "function")
    return Kind(name, "record", fields=lambda: found)


def number_kind(name, size):
    """The kind of a type that debuggers know themselves."""
    others = {"Bool": "bool", "Char": "character", "f32": "float", "f64": "float"}
    encoding = others.get(name, "signed" if name.startswith("i") else "unsigned")
    return Kind(name, "number", encoding=encoding, size=size)


def structure_kind(name, fields):
    """The kind of a type that is a structure in the word itself."""
    return Kind(name, "unknown" if fields else "unit")
