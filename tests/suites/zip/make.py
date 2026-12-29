"""Writes made/: zip files that other programs made, and files that are broken or that want to
do harm. list.json has the files in each: the bytes as a text, or null if they have to be refused.
null in place of all means that the whole has to be refused. Needs zip, 7z, and jar."""

import io
import json
import os
import pathlib
import struct
import subprocess
import tempfile
import warnings
import zipfile

warnings.simplefilter("ignore")
made = pathlib.Path(__file__).with_name("made").resolve()
made.mkdir(exist_ok=True)
right = {}
TREE = {"a.txt": "tea\n", "dir/b.txt": "cake " * 300, "dir/deep/é 日本.txt": "x", "empty.txt": ""}
DAY = (2026, 12, 23, 12, 0, 0)


def add(name, content, files):
    (made / name).write_bytes(content)
    right[name] = files


def by(name, command, files):
    """A zip file that `command` makes of the files in TREE, or of what it reads."""
    with tempfile.TemporaryDirectory() as folder:
        for path, text in TREE.items():
            file = pathlib.Path(folder, path)
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text)
            os.utime(file, (1_700_000_000, 1_700_000_000))
        subprocess.run(command, cwd=folder, shell=True, check=True, stdout=subprocess.DEVNULL)
        content = pathlib.Path(folder, "out.zip").read_bytes()
    add(name, content, files)


def python(files, method=zipfile.ZIP_DEFLATED, comment=b""):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", method) as archive:
        archive.comment = comment
        for name, text in files:
            info = zipfile.ZipInfo("x", DAY)
            info.filename = name
            info.compress_type = method
            archive.writestr(info, text)
    return out.getvalue()


def changed(content, old, new, count=-1):
    assert old in content
    return content.replace(old, new, count)


folders = TREE | {"dir/": "", "dir/deep/": ""}
nothing = dict.fromkeys(TREE)
by("info-zip.zip", "zip -q -r out.zip .", folders)
by("info-zip-stored.zip", "zip -q -0 -D -r out.zip .", TREE)
by("info-zip-64.zip", "zip -q -D -fz -r out.zip .", TREE)
by("info-zip-bzip2.zip", "zip -q -D -Z bzip2 out.zip dir/b.txt", {"dir/b.txt": None})
by("info-zip-password.zip", "zip -q -D -P secret out.zip dir/b.txt", {"dir/b.txt": None})
by("info-zip-from-a-pipe.zip", "cat dir/b.txt | zip -q out.zip -", {"-": TREE["dir/b.txt"]})
by("info-zip-to-a-pipe.zip", "zip -q -D -r - . -x out.zip | cat > out.zip", TREE)
by("info-zip-link.zip", "ln -s /etc/passwd link; zip -q -y out.zip link a.txt", {"link": "/etc/passwd", "a.txt": "tea\n"})
by("7-zip.zip", "7z a -bd -tzip out.zip a.txt dir empty.txt", folders)
by("7-zip-lzma.zip", "7z a -bd -tzip -mm=LZMA out.zip dir/b.txt", {"dir/b.txt": None} )
by("7-zip-deflate64.zip", "7z a -bd -tzip -mm=Deflate64 out.zip dir/b.txt", {"dir/b.txt": None})
by("7-zip-aes.zip", "7z a -bd -tzip -psecret -mem=AES256 out.zip dir/b.txt", {"dir/b.txt": None})
by("jar.zip", "jar --create --no-manifest --file out.zip a.txt dir empty.txt", folders)

two = [("a.txt", "tea"), ("b.txt", "cake " * 50)]
usual = python(two, zipfile.ZIP_STORED)
both = dict(two)
add("python.zip", python(two), both)
add("python-zstd.zip", python(two, zipfile.ZIP_ZSTANDARD), both)
add("python-comment.zip", python(two, comment=b"a comment"), both)
add("nothing.zip", python([]), {})
add("comment-like-an-end.zip", python(two, comment=b"PK\x05\x06" + b"\xff" * 18), both)
add("before-it.zip", b"#!/bin/sh\nexit\n" + usual, both)
add("old-letters.zip", changed(python([("aaaa.txt", "x")]), b"aaaa.txt", b"caf\x82.txt"), {"café.txt": "x"})

for name, path in {
    "up": "../evil", "up-later": "a/../../evil", "root": "/etc/evil", "drive": "C:/evil",
    "backslash": "..\\evil", "line": "a\nb", "no-name": "",
}.items():
    add(f"name-{name}.zip", python([(path, "x")]), None)
# `bsdtar` writes such names for a folder, and every program reads them as the ones without it.
add("name-here.zip", python([("./evil", "x")]), {"evil": "x"})
add("name-zero.zip", changed(python([("aXb.txt", "x")]), b"aXb.txt", b"a\0b.txt"), None)
add("twice.zip", python([("a.txt", "x"), ("a.txt", "y")]), None)
add("file-and-folder.zip", python([("a", "x"), ("a/b", "y")]), {"a": "x", "a/b": "y"})
add("another-name-inside.zip", changed(usual, b"a.txt", b"x.txt", 1), {"a.txt": None, "b.txt": two[1][1]})
add("changed-byte.zip", changed(usual, b"tea", b"tee"), {"a.txt": None, "b.txt": two[1][1]})
end = usual.rindex(b"PK\x05\x06")
start = usual.index(b"PK\x01\x02")
add("first-half.zip", usual[:len(usual) // 2], None)
add("no-end.zip", usual[:end], None)
add("list-behind-the-end.zip", usual[:end + 16] + b"\xf0\xff\xff\x00" + usual[end + 20:], None)
add("more-in-the-count.zip", usual[:end + 8] + b"\x03\x00\x03\x00" + usual[end + 12:], None)
add("fewer-in-the-count.zip", usual[:end + 8] + b"\x01\x00\x01\x00" + usual[end + 12:], None)
add("size-too-small.zip", usual[:start + 24] + struct.pack("<I", 1) + usual[start + 28:], {"a.txt": None, "b.txt": two[1][1]})
second = usual.index(b"PK\x01\x02", start + 1)
add("two-names-for-one-place.zip", usual[:second + 42] + bytes(4) + usual[second + 46:], None)
add("no-zip.zip", b"this is only text and not a zip file at all, whatever its name says", None)
add("empty-file.zip", b"", None)
(made / "list.json").write_text(json.dumps(right, indent=1, ensure_ascii=False) + "\n")
