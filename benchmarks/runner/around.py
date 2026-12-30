"""The group `around`: how fast programs start, what they weigh, and how long the compilers take."""

import itertools
import os
import re
import shutil
import subprocess
import time

from runner import measure, programs, report

HELLO = programs.Program("around", "hello", "", "", "", False)
# The large program is this many copies of `real/registry`, each a module of its own.
COPIES = 20
FOLDER = programs.OUT / "around"
STARTS = 15


def run(cores, keep, now):
    """Measures all of it and prints two tables."""
    programs.build_ours("around/hello", [HELLO.folder / "ours.ast"])
    programs.build_rust(["hello"])
    programs.call(["go", "build", "-o", programs.OUT / "go/", "./around/hello"], cwd=programs.HERE)
    times = {"start": starts(cores), **compilers()}
    numbers = report.of_group(times, {})
    for language in ("ours", "rust", "go"):
        numbers["start"][language]["file_kb"] = size(language) // 1024
    report.show("around", numbers)
    sizes = [f"{report.NAMES[name]} {one['file_kb'] / 1024:.1f} MB" for name, one in numbers["start"].items() if "file_kb" in one]
    print("The file of `hello`: " + ", ".join(sizes))
    print("`large` has %d modules with about 100 lines each. `change`: one of them is different." % COPIES)
    report.changes("around", numbers, now)
    report.save(report.LAST, "around", numbers, now)
    if keep:
        report.save(report.KEPT, "around", numbers, now)


def starts(cores):
    """The time until a program says `hello`, and its memory then."""
    found = {language: measure.Times() for language in HELLO.languages}
    for _, language in itertools.product(range(STARTS), HELLO.languages):
        core = cores.quiet()
        before = time.perf_counter()
        process = subprocess.Popen(
            [*map(str, programs.started(HELLO, language))],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=programs.environment(),
            preexec_fn=lambda: os.sched_setaffinity(0, {core}),
        )
        process.stdout.readline()
        found[language].rounds.append((time.perf_counter() - before) * 1e6)
        found[language].memory = max(found[language].memory, measure.most_memory(process.pid))
        process.communicate()
    return found


def size(language):
    return programs.started(HELLO, language)[0].stat().st_size


def compilers():
    """How long it takes to check and to build. Node has nothing to build."""
    shutil.rmtree(FOLDER, ignore_errors=True)
    makers = {"ours": Ours(), "rust": Rust(), "go": Go()}
    found = {}
    for size_name, copies, rounds in [("small", 0, 3), ("large", COPIES, 2)]:
        for maker in makers.values():
            maker.write(copies)
        kinds = [size_name] if copies == 0 else [size_name, "change"]
        for round_number, kind, action in itertools.product(range(rounds), kinds, ["check", "build"]):
            for language, maker in makers.items():
                # New texts in the modules, so that nothing of them was compiled before.
                changed = [copies // 2] if kind == "change" else range(max(copies, 1))
                maker.change(changed, f"{action}{kind}{round_number}")
                before = time.perf_counter()
                programs.call(getattr(maker, action), cwd=maker.folder, env=maker.environment)
                times = found.setdefault(f"{action} {kind}", {}).setdefault(language, measure.Times())
                times.rounds.append((time.perf_counter() - before) * 1e6)
    order = ["check small", "check large", "check change", "build small", "build large", "build change"]
    return {name: found[name] for name in order}


class Maker:
    """The small and the large program in one language. `mark` is a text that every change replaces."""

    environment = dict(os.environ)

    def write(self, copies):
        self.files = {}
        for number in range(copies):
            self.files[number] = (self.path(number), self.module(number))
        if copies == 0:
            self.files[0] = (self.main, (HELLO.folder / self.source).read_text().replace("hello", "hello~"))
        else:
            self.main.write_text(self.calls(range(copies)))

    def change(self, numbers, mark):
        for number in numbers:
            path, text = self.files[number]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text.replace('"Name ', f'"Name {mark} ').replace("hello~", f"hello {mark}"))

    def copied(self):
        return (programs.HERE / "real/registry" / self.source).read_text()


class Ours(Maker):
    source = "ours.ast"
    folder = FOLDER / "ours"
    main = folder / "src/main.ast"
    check = [programs.ASTERION, "check", "."]
    build = [programs.ASTERION, "build", "."]

    def path(self, number):
        return self.folder / f"src/part_{number}.ast"

    def module(self, number):
        shutil.copy(programs.HERE / "shared/rounds.ast", self.folder / "src/rounds.ast")
        text = self.copied().replace("fn main() {", "pub fn run() -> Unit does Env, Clock, Console {")
        imports = "import std/system/env (Env)\nimport std/time (Clock)\n\nimport rounds\n"
        return text.replace("import rounds\n", imports)

    def calls(self, numbers):
        imports = "".join(f"import part_{number}\n" for number in numbers)
        return imports + "\nfn main() {\n" + "".join(f"  part_{number}.run()\n" for number in numbers) + "}\n"


class Rust(Maker):
    source = "rust.rs"
    folder = FOLDER / "rust"
    main = folder / "src/main.rs"
    # `rust-toolchain.toml` of the compiler counts only in its folder.
    build = ["cargo", "build", "--quiet", "--release", "--offline"]
    check = ["cargo", "check", "--quiet", "--offline"]

    def write(self, copies):
        self.main.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(programs.COMPILER / "rust-toolchain.toml", self.folder)
        shutil.copy(programs.HERE / "shared/rounds.rs", self.folder / "src/rounds.rs")
        text = '[package]\nname = "large"\nedition = "2024"\n[lints.rust]\ndead_code = "allow"\n[workspace]\n'
        (self.folder / "Cargo.toml").write_text(text)
        super().write(copies)

    def path(self, number):
        return self.folder / f"src/part_{number}.rs"

    def module(self, number):
        text = self.copied().replace("fn main() {", "pub fn run() {")
        return text.replace("rounds::", "crate::rounds::")

    def calls(self, numbers):
        modules = "".join(f"mod part_{number};\n" for number in numbers)
        return f"mod rounds;\n{modules}\nfn main() {{\n" + "".join(f"    part_{n}::run();\n" for n in numbers) + "}\n"


class Go(Maker):
    source = "go.go"
    folder = FOLDER / "go"
    main = folder / "main.go"
    build = ["go", "build", "-o", "large", "."]
    # What people run to see mistakes: it checks the types, and looks for a few usual mistakes.
    check = ["go", "vet", "./..."]

    def write(self, copies):
        (self.folder / "shared").mkdir(parents=True, exist_ok=True)
        (self.folder / "go.mod").write_text("module benchmarks\n\ngo 1.24\n")
        shutil.copy(programs.HERE / "shared/rounds.go", self.folder / "shared/rounds.go")
        super().write(copies)

    def path(self, number):
        return self.folder / f"part{number}/part.go"

    def module(self, number):
        text = re.sub(r"^package main", f"package part{number}", self.copied())
        return text.replace("func main() {", "func Run() {")

    def calls(self, numbers):
        imports = "".join(f'\t"benchmarks/part{number}"\n' for number in numbers)
        calls = "".join(f"\tpart{number}.Run()\n" for number in numbers)
        return f"package main\n\nimport (\n{imports})\n\nfunc main() {{\n{calls}}}\n"
