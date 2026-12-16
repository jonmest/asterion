# 06 — Workflow

How a change gets from an idea to a release.

## 1. Changing the Language
- **[WFL-01]** **Spec first:** Behavior changes SHALL be made in `design/spec/` before or together with the code. If code and specification disagree, the specification is right until it is changed on purpose.
- **[WFL-02]** A change to the specification SHALL state: the problem with an example, the new rule text, what existing code breaks, which other rules it touches, and how it will be tested. It SHALL update at least one program in `design/examples/` if it affects everyday code.
- **[WFL-03]** Rules that promise safety (modes, effects, tasks, cleanup) need more than an argument on paper. They SHALL be covered by the Lean model, or by the interpreter's safety checks under random testing (`[TST-15]`), before they are called stable.

## 2. Decisions
- **[WFL-04]** A decision that is expensive to reverse SHALL be recorded in `design/decisions/NNNN-title.md`, on one page: the context, the options with their costs, the choice, and what would make us reconsider. This includes new crates or dependencies between crates, new third-party dependencies, changes to a standard, a lint, or a limit, and changes to the promises in `design.md`.
- **[WFL-05]** Accepted records are not edited. A new record replaces an old one and links to it.

## 3. Changing the Code
- **[WFL-06]** A change does one thing and is small enough to review in one sitting, as a rule under 400 changed lines without generated files and snapshots. Refactoring and behavior changes are separate.
- **[WFL-07]** **Done** means:
  1. `just check` passes.
  2. New behavior has conformance tests for the accepted and the rejected case, named after the rule.
  3. Diagnostics are written for users and have been read in the terminal.
  4. Documentation and examples match.
  5. No ratchet got worse, and no suppression was added without a reason.
- **[WFL-08]** Review looks at what tools cannot check: whether the change solves the right problem, whether names and structure make it easy to understand, whether something could be deleted, and whether the tests would notice if the code were wrong. Formatting and anything a lint covers is not discussed; if the same comment is made twice, it becomes a lint.
- **[WFL-09]** Commit messages say what changes and why, with the rule IDs concerned. The `main` branch always passes `just check`.

## 4. Working with AI Assistants
- **[WFL-10]** Generated code meets the same standards, and the person who submits it is responsible for it. An assistant SHALL NOT make a check pass by weakening it: changes to lints, limits, ratchets, snapshots, or existing tests are shown separately and approved by a person.
- **[WFL-11]** Tasks given to an assistant SHOULD name the rules to implement, the crate, and the tests that must pass. `AGENTS.md` in the repository root SHALL contain the commands, the layer rules, and links to these documents, and stay under 100 lines.

## 5. Staying Healthy
- **[WFL-12]** **Health review**, once per milestone: read the list of exceptions (`[GRD-18]`), the ratchets, the slowest tests, the largest files, and the modules changed most often. Pick the worst three and fix them before the next milestone starts.
- **[WFL-13]** A milestone is finished when its acceptance tests pass and its health review is done, not when its features are written.
- **[WFL-14]** Toolchain and dependencies are updated once a month in a change of their own.
