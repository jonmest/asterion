"""Writes made/: tar files that GNU tar and Python made, and files that are broken or that want to do
harm, and go.json with what Go reads in its own files. made/list.json has what `extract` leaves
in a folder for each: the text of a file, `-> path` for a link, or null for a folder. null in place of
all means that the whole has to be refused. Needs GNU tar, Python 3.12, and Go."""

import io
import json
import os
import pathlib
import subprocess
import tarfile
import tempfile

here = pathlib.Path(__file__).parent.resolve()
made = here / "made"
made.mkdir(exist_ok=True)
right = {}
LONG = "/".join(["a long name of a folder"] * 8)
TREE = {"a.txt": "tea\n", "dir/b.txt": "cake " * 300, "dir/deep/é 日本.txt": "x", "empty.txt": "", LONG + "/c.txt": "long"}
DAY = 1_798_027_200


def add(name, content, files):
    (made / name).write_bytes(content)
    right[name] = files


def by(name, command, files):
    """A tar file that `command` makes of the files in TREE."""
    with tempfile.TemporaryDirectory() as folder:
        for path, text in TREE.items():
            file = pathlib.Path(folder, path)
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text)
            os.utime(file, (DAY, DAY))
        os.symlink("a.txt", pathlib.Path(folder, "link"))
        os.link(pathlib.Path(folder, "a.txt"), pathlib.Path(folder, "same.txt"))
        subprocess.run(command, cwd=folder, shell=True, check=True)
        content = pathlib.Path(folder, "out.tar").read_bytes()
    add(name, content, files)


def python(entries, form=tarfile.PAX_FORMAT):
    """Entries are a name, a kind, and a text or where a link leads."""
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=form) as archive:
        for name, kind, text in entries:
            info = tarfile.TarInfo("x")
            info.name, info.type, info.mtime = name, kind, DAY
            if kind == tarfile.REGTYPE:
                info.size = len(text.encode())
                archive.addfile(info, io.BytesIO(text.encode()))
            else:
                info.linkname = text
                archive.addfile(info)
    return out.getvalue()


def folders_of(files):
    names = {}
    for path in files:
        parts = path.split("/")[:-1]
        for count in range(len(parts)):
            names["/".join(parts[: count + 1])] = None
    return names


whole = TREE | folders_of(TREE) | {"link": "-> a.txt", "same.txt": "tea\n"}
names = "a.txt dir empty.txt 'a long name of a folder' link same.txt"
for form in ["gnu", "oldgnu", "pax", "posix"]:
    by(f"{form}.tar", f"tar --format={form} -cf out.tar {names}", whole)
by("from-the-folder.tar", "tar --exclude=./out.tar -cf out.tar .", whole)
by("large-blocks.tar", f"tar -b 128 -cf out.tar {names}", whole)
by("v7.tar", "tar --format=v7 -cf out.tar a.txt dir/b.txt", {"a.txt": TREE["a.txt"], "dir": None, "dir/b.txt": TREE["dir/b.txt"]})
by("holes.tar", "truncate -s 1M holes; tar -S -cf out.tar holes", None)
by("label.tar", "tar -V 'a label' -cf out.tar a.txt", {"a.txt": "tea\n"})

FILE, LINK, SAME = tarfile.REGTYPE, tarfile.SYMTYPE, tarfile.LNKTYPE
two = [("a.txt", FILE, "tea"), ("dir/b.txt", FILE, "cake")]
usual = python(two)
add("python.tar", usual, {"a.txt": "tea", "dir": None, "dir/b.txt": "cake"})
add("nothing.tar", python([]), {})
add("twice.tar", python([*two, ("a.txt", FILE, "later")]), {"a.txt": "later", "dir": None, "dir/b.txt": "cake"})
bad = {
    "up": "../a", "up-later": "a/../../b", "root": "/etc/passwd", "back": "a\\b", "drive": "C:/a", "line": "a\nb",
}
for label, name in bad.items():
    add(f"name-{label}.tar", python([(name, FILE, "x")]), None)
links = {
    "root": ("l", "/etc/passwd", None), "up": ("l", "../a", None), "deep": ("a/b/l", "../../c", {"a": None, "a/b": None, "a/b/l": "-> ../../c"}),
    "deep-out": ("a/b/l", "../../../c", None), "back-later": ("a/l", "b/../../../c", None), "empty": ("l", "", None),
}
for label, (name, to, files) in links.items():
    add(f"link-{label}.tar", python([(name, LINK, to)]), files)
# The first link leads to the folder itself, so the second one is outside of it.
add("link-on-link.tar", python([("y", LINK, "."), ("x", LINK, "y/../secret")]), None)
add("through-a-link.tar", python([("d", LINK, "."), ("d/a", FILE, "x")]), None)
add("same-out.tar", python([("l", SAME, "../../etc/passwd")]), None)
add("same-before.tar", python([("l", SAME, "a.txt"), *two]), None)
# As GNU `tar` writes two links that are one on the disk.
add("same-link.tar", python([("l", LINK, "a.txt"), ("m", SAME, "l"), *two]), {"a.txt": "tea", "dir": None, "dir/b.txt": "cake", "l": "-> a.txt", "m": "-> a.txt"})
add("device.tar", python([("zero", tarfile.CHRTYPE, "")]), None)
add("pipe.tar", python([("pipe", tarfile.FIFOTYPE, "")]), None)
add("folder-and-file.tar", python([("a/b", FILE, "x"), ("a", FILE, "x")]), None)

add("first-half.tar", usual[:700], None)
add("no-end.tar", usual[:2048], {"a.txt": "tea", "dir": None, "dir/b.txt": "cake"})
add("one-zero-block.tar", usual[:2048] + bytes(512), {"a.txt": "tea", "dir": None, "dir/b.txt": "cake"})
add("changed-byte.tar", b"b" + usual[1:], None)
add("empty.tar", b"", None)
add("no-tar.tar", b"This is a text. " * 100, None)
add("after-the-end.tar", usual + b"anything", {"a.txt": "tea", "dir": None, "dir/b.txt": "cake"})


def with_records(records):
    """A file whose size and name come from a head of `pax` with these bytes."""
    head = tarfile.TarInfo("PaxHeaders/x")
    head.type, head.size = tarfile.XHDTYPE, len(records)
    filled = records + bytes(-len(records) % 512)
    return head.tobuf(tarfile.USTAR_FORMAT) + filled + usual


for label, records in {
    "length": b"99 path=a\n", "no-sign": b"8 pathx\n", "no-end": b"9 path=ab", "huge": b"99999999999999999999 path=a\n",
    "zero": b"0 path=a\n", "name-with-zero": b"12 path=a\0b\n", "size": b"10 size=x\n", "negative": b"12 size=-10\n",
}.items():
    add(f"records-{label}.tar", with_records(records), None)
add("records-many.tar", with_records(b"1048580 path=" + b"a" * 1048566 + b"\n"), None)

(made / "list.json").write_text(json.dumps(right, ensure_ascii=False, indent=1) + "\n")
files = sorted((here / "go/testdata").glob("*.tar"))
found = subprocess.run(["go", "run", here / "oracle.go", *files], capture_output=True, check=True).stdout
(here / "go.json").write_bytes(found)
