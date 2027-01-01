# `asterion-steps`

Counts the instructions of a native program between marks that it writes (decision 0137). It is a tool for tests: `just runtime` builds it and puts it next to `asterion`, and no release has it.

```text
asterion-steps <program> <arguments>
```

A line `mark: <text>` on the standard error of the program begins a count, and the next mark ends it. After `mark: -` nothing is counted. The tool passes on the standard output of the program and adds a line `steps: <number> <text>` for each count at the end.

- **`traced.rs`** runs the program under `ptrace`. While nothing is counted, it stops only when the program calls the system, to look for a mark. While something is counted, the thread that wrote the mark stops after each instruction, and all others run on.

`asterion-steps --is-optimized` says whether it was built with all optimizations, and so whether the runtime library was, which the same command builds.

It takes some microseconds for each instruction, so what is counted should be short. It works on x86-64 only.

The test that uses it is `files/clean_forms.rs` of `asterion-cli`.
