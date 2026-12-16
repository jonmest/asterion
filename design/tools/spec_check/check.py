"""Checks the design documents: code examples, rule IDs, example programs, and the plan.

Run it with `python3 design/tools/spec_check/check.py`. It prints every problem and exits with
code 1 if there are any.
"""

import re
import sys
import tomllib
from collections import Counter
from collections.abc import Callable, Iterator
from pathlib import Path

from parser import Parser, SyntaxProblem, ex, file, frag, lex

HERE = Path(__file__).parent
DESIGN = HERE.parent.parent
RULE_ID = r"\[[A-Z]+-[0-9]+\]"


def parses(parse: Callable[[str], object], code: str) -> bool:
    """Whether `parse` accepts `code`."""
    try:
        parse(code)
    except SyntaxProblem:
        return False
    return True


def signatures(code: str) -> None:
    """Parses function signatures without bodies, as used for library functions."""
    parser = Parser(lex(code))
    while parser.c.k != "eof":
        parser.sig()
        parser.sep("eof")


def cases(name: str) -> list[str]:
    """The test cases in one file of `cases/`."""
    return (HERE / "cases" / name).read_text(encoding="utf-8").rstrip("\n").split("\n----\n")


def check_cases() -> Iterator[str]:
    """Runs the grammar's own test cases."""
    for name, parse in (("statements", frag), ("files", file)):
        for code in cases(f"{name}_valid.txt"):
            if not parses(parse, code):
                yield f"should be accepted: {code}"
        for code in cases(f"{name}_invalid.txt"):
            if parses(parse, code):
                yield f"should be rejected: {code}"
    for case in cases("same_meaning.txt"):
        left, right = case.split("\n====\n")
        if ex(left) != ex(right):
            yield f"should mean the same: {left!r} and {right!r}"
    for case in cases("statement_count.txt"):
        count, code = case.split("\n====\n")
        if len(frag(code)) != int(count):
            yield f"should be {count} statement(s): {code!r}"


def check_code(documents: list[Path]) -> Iterator[str]:
    """Parses every code block marked `ml` and every example program."""
    for path in documents:
        for block in re.findall(r"```ml\n(.*?)```", path.read_text(encoding="utf-8"), re.DOTALL):
            if not any(parses(parse, block) for parse in (file, frag, signatures)):
                yield f"{path.relative_to(DESIGN)}: this example does not parse:\n{block}"
    for path in sorted((DESIGN / "examples").rglob("*.ast")):
        try:
            file(path.read_text(encoding="utf-8"))
        except SyntaxProblem as problem:
            yield f"{path.relative_to(DESIGN)}: {problem}"


def check_fences(documents: list[Path]) -> Iterator[str]:
    """Checks that every code block is opened with a language and closed again."""
    for path in documents:
        inside = False
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line.lstrip().startswith("```"):
                continue
            has_language = line.strip() != "```"
            if has_language == inside:
                yield f"{path.relative_to(DESIGN)}:{number}: unexpected {line.strip()}"
            inside = has_language
        if inside:
            yield f"{path.relative_to(DESIGN)}: the last code block is not closed"


def check_rules(documents: list[Path]) -> Iterator[str]:
    """Checks that every rule is defined once and every mentioned rule exists."""
    texts = {path: path.read_text(encoding="utf-8") for path in documents}
    defined = Counter(
        rule for text in texts.values() for rule in re.findall(rf"^- \*\*({RULE_ID})\*\*", text, re.M)
    )
    withdrawn = {
        rule
        for text in texts.values()
        for rule in re.findall(rf"^- \*\*({RULE_ID})\*\* \*Withdrawn", text, re.M)
    }
    yield from (f"{rule} is defined {count} times" for rule, count in defined.items() if count > 1)
    for path, text in texts.items():
        for rule in sorted(set(re.findall(rf"`({RULE_ID})`", text))):
            if rule not in defined:
                yield f"{path.relative_to(DESIGN)}: {rule} does not exist"
            elif rule in withdrawn:
                yield f"{path.relative_to(DESIGN)}: {rule} is withdrawn"


def expand(entry: str, defined: set[str]) -> list[str]:
    """Turns `LEX-01..LEX-03` into the rules that exist in that range."""
    first, _, last = entry.partition("..")
    if not last:
        return [entry]
    prefix, low = first.split("-")
    high = last.split("-")[1]
    return sorted(
        rule
        for rule in defined
        if rule.split("-")[0] == prefix and int(low) <= int(rule.split("-")[1]) <= int(high)
    )


def check_plan() -> Iterator[str]:
    """Checks that every language rule belongs to exactly one milestone."""
    text = "\n".join(p.read_text(encoding="utf-8") for p in sorted((DESIGN / "spec").glob("*.md")))
    found = re.findall(r"^- \*\*\[([A-Z]+-[0-9]+)\]\*\*(?! \*Withdrawn)", text, re.M)
    defined = set(found)
    plan = tomllib.loads((DESIGN / "plan" / "rule-milestones.toml").read_text(encoding="utf-8"))
    planned = Counter(rule for entries in plan.values() for e in entries for rule in expand(e, defined))
    yield from (f"plan: {rule} has no milestone" for rule in sorted(defined - planned.keys()))
    yield from (f"plan: {rule} does not exist" for rule in sorted(planned.keys() - defined))
    yield from (f"plan: {rule} has {n} milestones" for rule, n in sorted(planned.items()) if n > 1)


def main() -> int:
    """Runs all checks and returns the exit code."""
    sys.setrecursionlimit(5000)
    folders = ("spec", "engineering", "plan")
    documents = [DESIGN / "design.md", *(p for f in folders for p in sorted((DESIGN / f).glob("*.md")))]
    problems = [
        *check_cases(),
        *check_fences(documents),
        *check_code(documents),
        *check_rules(documents),
        *check_plan(),
    ]
    print("\n".join(problems) if problems else "The design documents are consistent.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
