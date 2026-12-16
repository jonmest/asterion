"""Checks the documents: code fences and rule IDs.

The code in the documents is checked by `cargo xtask check`, with the real parser.

Run it with `python3 design/tools/spec_check/check.py`. It prints every problem and exits with
code 1 if there are any.
"""

import re
import sys
from collections import Counter
from collections.abc import Iterator
from pathlib import Path

HERE = Path(__file__).parent
DESIGN = HERE.parent.parent
REPOSITORY = DESIGN.parent
RULE_ID = r"\[[A-Z]+-[0-9]+\]"


def check_fences(documents: list[Path]) -> Iterator[str]:
    """Checks that every code block is opened with a language and closed again."""
    for path in documents:
        inside = False
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if not line.lstrip().startswith("```"):
                continue
            has_language = line.strip() != "```"
            if has_language == inside:
                yield f"{path.relative_to(REPOSITORY)}:{number}: unexpected {line.strip()}"
            inside = has_language
        if inside:
            yield f"{path.relative_to(REPOSITORY)}: the last code block is not closed"


def check_rules(documents: list[Path]) -> Iterator[str]:
    """Checks that every rule is defined once and every mentioned rule exists."""
    texts = {path: path.read_text(encoding="utf-8") for path in documents}
    defined = Counter(
        rule
        for text in texts.values()
        # One line may define several, as in `- **[STD-07]**, **[PAT-03]** Text`.
        for start in re.findall(rf"^- ((?:\*\*{RULE_ID}\*\*(?:, )?)+)", text, re.M)
        for rule in re.findall(RULE_ID, start)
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
                yield f"{path.relative_to(REPOSITORY)}: {rule} does not exist"
            elif rule in withdrawn:
                yield f"{path.relative_to(REPOSITORY)}: {rule} is withdrawn"


def check_core(core: list[Path], later: list[Path]) -> Iterator[str]:
    """Checks that the language never depends on a rule that is only an idea for later."""
    parked = {
        rule
        for path in later
        for rule in re.findall(rf"^- \*\*({RULE_ID})\*\*", path.read_text(encoding="utf-8"), re.M)
    }
    for path in core:
        for rule in sorted(set(re.findall(RULE_ID, path.read_text(encoding="utf-8"))) & parked):
            yield f"{path.relative_to(REPOSITORY)}: {rule} is not part of the language now"


def main() -> int:
    """Runs all checks and returns the exit code."""
    later = sorted((DESIGN / "later").glob("*.md"))
    core = [
        REPOSITORY / "README.md",
        *sorted((REPOSITORY / "docs").glob("*.md")),
        *sorted(DESIGN.glob("*.md")),
        *sorted((DESIGN / "spec").glob("*.md")),
    ]
    documents = [*core, *later]
    problems = [
        *check_fences(documents),
        *check_rules(documents),
        *check_core(core, later),
    ]
    print("\n".join(problems) if problems else "The documents are consistent.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
