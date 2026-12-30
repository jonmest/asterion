"""The group `services`: a web service with a real Postgres, under load from `wrk`. It needs Docker and `wrk`."""

import contextlib
import html
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request

from runner import measure, programs, report

FOLDER = programs.HERE / "services/web"
# The kinds of requests, and the path of each.
KINDS = {
    "text": "/text", "json": "/json", "one query": "/one",
    "20 queries": "/many?count=20", "page": "/page", "20 updates": "/changed?count=20",
}
IMAGE = "postgres:18-alpine"
# How many threads of the processor each one gets for itself, so that nobody takes the time of another one.
SERVICE, LOAD, DATABASE = 4, 2, 2
CONNECTIONS = 64
SECONDS = 2
# The services take turns, so that a busy moment does not hit only one of them.
TURNS = 2
PORT = 18231
TABLES = """
create table worlds (id bigint primary key, number bigint not null);
insert into worlds select id, id * 7919 % 10000 + 1 from generate_series(1, 10000) as id;
create table fortunes (id bigint primary key, message text not null);
insert into fortunes values (1, 'A good plan today beats a perfect one tomorrow'), (2, 'Tea is ready <b>now</b>'),
  (3, 'Whoever measures, knows & sleeps well'), (4, '<script>alert("no")</script>'), (5, 'Räksmörgås'),
  (6, 'Eine Zeile mit Umlauten: äöü'), (7, 'フォーチュン'), (8, 'Read the message, then read it again'),
  (9, 'The queue at the other desk is faster'), (10, 'Nothing is as lasting as a workaround'),
  (11, 'Turn it off and on again'), (12, 'It works on every machine but one');
analyze;
"""


def run(cores, keep, now):
    """Measures each service with each kind of request, and prints a table."""
    for tool in ("docker", "wrk"):
        if shutil.which(tool) is None:
            sys.exit(f"the services need `{tool}`, which is not installed")
    # Those that did the least in a second without us.
    time.sleep(1)
    chosen = cores.quiet_ones(SERVICE + LOAD + DATABASE)
    if len(chosen) < SERVICE + LOAD + DATABASE:
        sys.exit(f"the services need 8 threads of the processor for themselves, and only {len(chosen)} may be used here")
    for_service, for_load, for_database = chosen[:SERVICE], chosen[SERVICE:-DATABASE], chosen[-DATABASE:]
    commands = build()
    found = {}
    with postgres(for_database) as url:
        expected = None
        kinds_of_each = {language: kinds_of(language) for language in commands}
        for language, command in list(commands.items()) * TURNS:
            kinds = kinds_of_each[language]
            with service(command, url, for_service) as process:
                answers = checked(language, kinds)
                expected = expected or answers
                if any(answers[kind] != expected[kind] for kind in answers):
                    sys.exit(f"the services do not answer the same: {expected}\n{language}: {answers}")
                for kind in kinds:
                    # The first second is for starting: connections, and code that is not compiled yet.
                    load(KINDS[kind], 1, for_load)
                    numbers = {**load(KINDS[kind], SECONDS, for_load), "memory_kb": memory(process.pid)}
                    keep_better(found.setdefault(kind, {}), language, numbers)
    show(found)
    show_changes(found, now)
    report.save(report.LAST, "services", found, now)
    if keep:
        report.save(report.KEPT, "services", found, now)


def keep_better(by_language, language, numbers):
    """Keeps the turn with more requests, and how many the worst one had."""
    old = by_language.get(language)
    worst = min(numbers["per_second"], old["worst_per_second"] if old else numbers["per_second"])
    better = numbers if old is None or numbers["per_second"] > old["per_second"] else old
    by_language[language] = {**better, "worst_per_second": worst}


def build():
    """The command for each language."""
    programs.build_ours("services/web", [FOLDER / "ours.ast"])
    programs.build_rust(["web"], features=["services"])
    programs.call(["go", "build", "-o", programs.OUT / "go/", "./services/web"], cwd=programs.HERE)
    program = programs.Program("services", "web", "", "", "", True)
    return {language: programs.started(program, language) for language in ("ours", "rust", "go", "node")}


def kinds_of(language):
    """What a service can answer here. Node has no client for Postgres in its library."""
    if language != "node" or (programs.HERE / "node_modules/pg").exists():
        return list(KINDS)
    print("The requests with a database are left out for Node until somebody runs `npm install --prefix benchmarks`,")
    print("which loads the client `pg` that `package.json` names.")
    return ["text", "json"]


@contextlib.contextmanager
def postgres(cores):
    """A server whose files are in memory, for as long as the block runs. No login of the user is read."""
    name = f"asterion-l-bench-postgres-{os.getpid()}"
    with tempfile.TemporaryDirectory() as empty:
        docker = lambda *words, **more: programs.call(["docker", *words], env={**os.environ, "DOCKER_CONFIG": empty}, **more)
        docker(
            "run", "--detach", "--rm", "--name", name, "--publish", "127.0.0.1::5432", "--memory", "1g",
            "--shm-size", "256m", "--cpuset-cpus", ",".join(map(str, cores)), "--tmpfs", "/var/lib/postgresql",
            "--env", "PGDATA=/var/lib/postgresql/pg", "--env", "POSTGRES_PASSWORD=pw", IMAGE,
            "-c", "max_connections=100", "-c", "synchronous_commit=off",
        )
        try:
            # The first start of the image is one for its own setup, which does not listen to the network.
            wait(lambda: docker("exec", name, "sh", "-c", "pg_isready --quiet --host 127.0.0.1 || echo no") == "")
            docker("exec", name, "psql", "--quiet", "--username", "postgres", "--command", TABLES)
            port = docker("port", name, "5432/tcp").splitlines()[0].rsplit(":", 1)[1]
            yield f"postgres://postgres:pw@127.0.0.1:{port}/postgres?sslmode=disable"
        finally:
            docker("rm", "--force", "--volumes", name)


@contextlib.contextmanager
def service(command, url, cores):
    """A service that is ready to answer."""
    process = subprocess.Popen(
        [*map(str, command), str(PORT)],
        stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
        env=programs.environment(DATABASE_URL=url), preexec_fn=lambda: os.sched_setaffinity(0, cores),
    )
    try:
        wait(lambda: process.poll() is None and get("/text"))
        yield process
    finally:
        process.send_signal(signal.SIGTERM)
        process.wait(timeout=20)


def wait(is_ready):
    end = time.monotonic() + 30
    while time.monotonic() < end:
        with contextlib.suppress(OSError):
            if is_ready():
                return
        time.sleep(0.2)
    sys.exit("a server did not start within 30 seconds")


def get(path):
    with urllib.request.urlopen(f"http://127.0.0.1:{PORT}{path}", timeout=5) as answer:
        return answer.read().decode()


def checked(language, kinds):
    """What does not depend on chance in the answers, which has to be the same everywhere."""
    for kind in kinds:
        rows = len(re.findall(r'"id": ?\d+, ?"number": ?\d+', get(KINDS[kind])))
        if "20" in kind and rows != 20:
            sys.exit(f"{language} gives {rows} rows for {kind}, not 20")
    return {kind: html.unescape(get(KINDS[kind])).strip() for kind in kinds if kind in ("text", "json", "page")}


def load(path, seconds, cores):
    """Requests in each second, the middle and the slowest hundredth of the answers in microseconds."""
    said = programs.call([
        "taskset", "--cpu-list", ",".join(map(str, cores)), "wrk", "--threads", str(len(cores)), "--connections",
        str(CONNECTIONS), "--duration", f"{seconds}s", "--latency", f"http://127.0.0.1:{PORT}{path}",
    ])
    if "Non-2xx" in said or "Socket errors" in said:
        sys.exit(f"{path}: some requests failed\n{said}")
    units = {"us": 1, "ms": 1000, "s": 1_000_000}
    part = lambda share: re.search(rf"^\s+{share}%\s+([\d.]+)(us|ms|s)", said, re.MULTILINE)
    latency = lambda share: round(float(part(share)[1]) * units[part(share)[2]])
    each_second = float(re.search(r"Requests/sec:\s+([\d.]+)", said)[1])
    return {"per_second": round(each_second), "middle_us": latency(50), "slowest_us": latency(99)}


def memory(process):
    """The memory of a process and those that it started, where what they share counts once."""
    children = programs.call(["ps", "-o", "pid=", "--pid", str(process), "--ppid", str(process)]).split()
    parts = [open(f"/proc/{child}/smaps_rollup").read() for child in children]
    return sum(int(re.search(r"^Pss:\s+(\d+)", part, re.MULTILINE)[1]) for part in parts)


def is_noisy(one):
    """Whether the turns differ by more than a tenth."""
    return one["per_second"] > one["worst_per_second"] * (1 + measure.LARGE_SPREAD)


def show(found):
    """What each language does in a second, how long the middle and the slowest hundredth of the answers take,
    and the memory."""
    languages = list(found["text"])
    rows = [["services", *[report.NAMES[language] for language in languages]]]
    parts = [
        ("a second", lambda one: f"{one['per_second']:,}" + "~" * is_noisy(one)),
        ("  middle, slowest ms", lambda one: f"{one['middle_us'] / 1000:.1f}, {one['slowest_us'] / 1000:.1f}"),
        ("  memory MB", lambda one: f"{one['memory_kb'] / 1024:.0f}"),
    ]
    for kind, by_language in found.items():
        for name, shown in parts:
            title = f"{kind}: {name}" if name == "a second" else name
            rows.append([title, *[shown(by_language[one]) if one in by_language else "" for one in languages]])
    print("\n".join(["", *report.table(rows)]))


def show_changes(found, now):
    """Which kinds of requests became slower than in the kept numbers."""
    kept = json.loads(report.KEPT.read_text()).get("services") if report.KEPT.exists() else None
    if kept is None or kept["machine"] != now["machine"]:
        print("There are no kept numbers of this machine to compare with.")
        return
    for kind, by_language in found.items():
        old, ours = kept["programs"][kind]["ours"], by_language["ours"]
        ratio = old["per_second"] / ours["per_second"]
        noise = max(1.2, *[one["per_second"] / one["worst_per_second"] for one in (old, ours)])
        if ratio > noise:
            print(f"  SLOWER  {kind}: {ratio:.2f} times the time of {kept['commit'][:9]}")
        elif ratio < 1 / noise:
            print(f"  faster  {kind}: {1 / ratio:.2f} times as many as {kept['commit'][:9]}")

