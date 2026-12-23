"""Writes made/: bytes that other programs made smaller. list.txt has the form of each file and the
file with the bytes that have to come out, `-` if it has to be refused, or `?` if both are right.
Needs gzip, pigz, zstd, and brotli. Run it with `python3 make.py`."""

import gzip
import pathlib
import random
import struct
import subprocess
import zlib

made = pathlib.Path(__file__).with_name("made")
chance = random.Random(17)
words = "tea cake order the a of price; {\"id\": 7}, <li>\n é日本".split(" ")
plain = {
    "empty": b"",
    "one": b"a",
    "text": " ".join(chance.choice(words) for _ in range(1500)).encode(),
    "noise": chance.randbytes(3000),
    "zeros": bytes(70_000),
    "both": chance.randbytes(500) * 40 + bytes(3000) + b"abc" * 5000,
}
lines = ["# Made by make.py: a file, its form, and what comes out"]


def add(name, form, content, right):
    (made / name).write_bytes(content)
    lines.append(f"{name} {form} {right}")


def run(command, content):
    return subprocess.run(command, input=content, stdout=subprocess.PIPE, check=True).stdout


def raw(content, level=9):
    packer = zlib.compressobj(level, zlib.DEFLATED, -15)
    return packer.compress(content) + packer.flush()


def member(content, flags, extra):
    """One member of a gzip file with the parts of the head that `flags` names."""
    head = b"\x1f\x8b\x08" + bytes([flags]) + struct.pack("<I", 1_700_000_000) + b"\x00\x03" + extra
    if flags & 2:
        head += struct.pack("<H", zlib.crc32(head) & 0xFFFF)
    return head + raw(content) + struct.pack("<II", zlib.crc32(content), len(content))


made.mkdir(exist_ok=True)
for name, content in plain.items():
    (made / f"{name}.plain").write_bytes(content)
    for level in ("-1", "-9"):
        add(f"{name}{level}.gz", "Gzip", run(["gzip", "-n", level], content), name)
    add(f"{name}-pigz.gz", "Gzip", run(["pigz", "-n", "-11"], content), name)
    for level in (0, 1, 9):
        add(f"{name}-{level}.zz", "Zlib", zlib.compress(content, level), name)
        add(f"{name}-{level}.deflate", "Deflate", raw(content, level), name)
    for options in (["-1"], ["-19"], ["--ultra", "-22", "--no-check"], ["--long=27", "-5"]):
        short = "".join(options).replace("--ultra", "").replace("--no-check", "-unchecked")
        packed = run(["zstd", "-q", "-c", *options], content)
        add(f"{name}{short.replace('--', '-').replace('=', '')}.zst", "Zstd", packed, name)
    for options in (["-q", "0"], ["-q", "5", "-w", "10"], ["-q", "11", "-w", "24"]):
        packed = run(["brotli", "-c", *options, "-"], content)
        add(f"{name}-{''.join(options).replace('-', '')}.br", "Brotli", packed, name)

text = plain["text"]
half = len(text) // 2
extra = struct.pack("<H", 6) + b"AB\x02\x00xy"
add("named.gz", "Gzip", member(text, 8, b"text.txt\0"), "text")
add("comment.gz", "Gzip", member(text, 16, b"a comment\0"), "text")
add("extra.gz", "Gzip", member(text, 4, extra), "text")
add("all-parts.gz", "Gzip", member(text, 31, extra + b"text.txt\0a comment\0"), "text")
add("two-members.gz", "Gzip", gzip.compress(text[:half], mtime=0) + gzip.compress(text[half:], mtime=0), "text")
add("an-empty-member.gz", "Gzip", gzip.compress(text, mtime=0) + gzip.compress(b"", mtime=0), "text")
add("reserved-flag.gz", "Gzip", member(text, 32, b""), "-")
add("other-method.gz", "Gzip", b"\x1f\x8b\x07" + gzip.compress(text, mtime=0)[3:], "-")
add("wrong-size.gz", "Gzip", gzip.compress(text, mtime=0)[:-1] + b"\x01", "-")
add("wrong-crc.gz", "Gzip", gzip.compress(text, mtime=0)[:-8] + bytes(4) + struct.pack("<I", len(text)), "-")
add("zeros-after-it.gz", "Gzip", gzip.compress(text, mtime=0) + bytes(512), "?")
add("junk-after-it.gz", "Gzip", gzip.compress(text, mtime=0) + b"junk", "?")
packer = zlib.compressobj(9, zlib.DEFLATED, 15, 9, zlib.Z_DEFAULT_STRATEGY, b"tea cake order")
add("dictionary.zz", "Zlib", packer.compress(text) + packer.flush(), "-")
add("small-window.zz", "Zlib", (lambda p: p.compress(text) + p.flush())(zlib.compressobj(9, zlib.DEFLATED, 9)), "text")
add("wrong-check.zz", "Zlib", zlib.compress(text)[:-1] + b"\x01", "-")
for strategy, name in ((zlib.Z_FIXED, "fixed"), (zlib.Z_HUFFMAN_ONLY, "huffman-only"), (zlib.Z_RLE, "runs")):
    packer = zlib.compressobj(9, zlib.DEFLATED, -15, 9, strategy)
    add(f"{name}.deflate", "Deflate", packer.compress(text) + packer.flush(), "text")
packer = zlib.compressobj(9, zlib.DEFLATED, -15)
flushed = b"".join(packer.compress(text[at:at + 100]) + packer.flush(zlib.Z_SYNC_FLUSH) for at in range(0, len(text), 100))
add("flushed.deflate", "Deflate", flushed + packer.flush(), "text")
first, second = (run(["zstd", "-q", "-c"], part) for part in (text[:half], text[half:]))
skipped = struct.pack("<II", 0x184D2A5F, 5) + b"hello"
add("two-frames.zst", "Zstd", first + second, "text")
add("skipped-frames.zst", "Zstd", skipped + first + skipped + second + skipped, "text")
add("only-a-skipped-frame.zst", "Zstd", skipped, "empty")
add("junk-after-it.zst", "Zstd", run(["zstd", "-q", "-c"], text) + b"junk", "-")
packed = run(["zstd", "-q", "-c", "--check"], text)
add("wrong-check.zst", "Zstd", packed[:-1] + bytes([packed[-1] ^ 1]), "-")
add("large-window.br", "Brotli", run(["brotli", "-c", "--large_window=30", "-"], text), "?")
(made / "list.txt").write_text("\n".join(lines) + "\n")
