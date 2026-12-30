"""The programs of `programs.txt`, and how each language builds and starts them."""

import hashlib
import os
import pathlib
import shutil
import subprocess
import sys
import time
from dataclasses import dataclass

HERE = pathlib.Path(__file__).resolve().parent.parent
COMPILER = HERE.parent / "compiler"
OUT = COMPILER / "target/bench"
ASTERION = COMPILER / "target/release/asterion"

# The files of each language, in the order of the columns.
FILES = {"ours": "ours.ast", "rust": "rust.rs", "go": "go.go", "node": "node.js", "ocaml": "ocaml.ml"}

# Go loads another version of itself if a module asks for one, and what is measured has to be the one here.
os.environ["GOTOOLCHAIN"] = "local"


@dataclass
class Program:
    """One line of `programs.txt`."""

    group: str
    name: str
    size: str
    tiny: str
    tiny_result: str
    all_cores: bool

    @property
    def folder(self):
        return HERE / self.group / self.name

    @property
    def languages(self):
        return [language for language, file in FILES.items() if (self.folder / file).exists()]


def read():
    """All programs, in the order of the file."""
    found = []
    for line in (HERE / "programs.txt").read_text().splitlines():
        fields = line.split()
        if not fields or fields[0].startswith("#"):
            continue
        place, size, tiny, result, *rest = fields
        group, name = place.split("/")
        found.append(Program(group, name, size, tiny, result, rest == ["all"]))
    return found


def call(command, **more):
    """Runs a tool, and ends with what it said if it fails."""
    done = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True, text=True, **more)
    if done.returncode != 0:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stdout}{done.stderr}")
    return done.stdout


def build(programs):
    """Builds what changed, optimized as people ship it. Gives the programs that OCaml is missing for."""
    for program in programs:
        build_ours(f"{program.group}/{program.name}", [program.folder / "ours.ast", HERE / "shared/rounds.ast"])
    build_rust([program.name for program in programs if "rust" in program.languages])
    (OUT / "go").mkdir(parents=True, exist_ok=True)
    call(["go", "build", "-o", OUT / "go/", *[f"./{p.group}/{p.name}" for p in programs]], cwd=HERE)
    for program in programs:
        if "ocaml" in program.languages and has_ocaml():
            build_ocaml(program)


def build_ours(name, files):
    """A package of the files, whose first one is its `main.ast`."""
    folder = OUT / "ours" / name
    text = [file.read_bytes() for file in files]
    compiler = [str(tool.stat().st_mtime_ns).encode() for tool in [ASTERION, ASTERION.parent / "asterion-start"]]
    digest = hashlib.sha256(b"\0".join(text + compiler)).hexdigest()
    mark = folder / "built"
    if mark.exists() and mark.read_text().split()[0] == digest:
        return
    shutil.rmtree(folder, ignore_errors=True)
    (folder / "src").mkdir(parents=True)
    for file, content in zip(files, text):
        (folder / "src" / ("main.ast" if file.name == "ours.ast" else file.name)).write_bytes(content)
    before = time.perf_counter()
    call([ASTERION, "build", folder])
    mark.write_text(f"{digest} {(time.perf_counter() - before) * 1000:.0f}")


def weight(program):
    """The size of our program in bytes, and how many milliseconds its last build took."""
    folder = OUT / "ours" / program.group / program.name
    return (folder / "dist/main").stat().st_size, int((folder / "built").read_text().split()[1])


def build_rust(names, features=()):
    """Programs of `Cargo.toml`. Cargo starts in the folder of the compiler, whose version of Rust it takes."""
    if not names:
        return
    chosen = [word for name in names for word in ["--bin", name]]
    command = ["cargo", "build", "--quiet", "--release", "--locked", "--manifest-path", HERE / "Cargo.toml"]
    chosen += [word for feature in features for word in ["--features", feature]]
    call([*command, "--target-dir", OUT / "rust", *chosen], cwd=COMPILER)


def build_ocaml(program):
    folder = OUT / "ocaml" / program.name
    folder.mkdir(parents=True, exist_ok=True)
    sources = []
    for file, name in [(HERE / "shared/rounds.ml", "rounds.ml"), (program.folder / "ocaml.ml", "main.ml")]:
        shutil.copy(file, folder / name)
        sources.append(name)
    call(["ocamlfind", "ocamlopt", "-O3", "-package", "unix", "-linkpkg", *sources, "-o", "main"], cwd=folder)


def has_ocaml():
    return shutil.which("ocamlfind") is not None


def started(program, language):
    """The command that starts a program that is built."""
    return {
        "ours": lambda: [OUT / "ours" / program.group / program.name / "dist/main"],
        "rust": lambda: [OUT / "rust/release" / program.name],
        "go": lambda: [OUT / "go" / program.name],
        "node": lambda: ["node", program.folder / "node.js"],
        "ocaml": lambda: [OUT / "ocaml" / program.name / "main"],
    }[language]()


def environment(**more):
    """What a program sees of the environment: nothing that is about a person."""
    return {"PATH": os.environ["PATH"], "HOME": str(OUT), "LANG": "C.UTF-8", **more}
