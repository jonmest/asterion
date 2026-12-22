# 0060 — Debugging Native Programs

**Date:** 2026-12-22

**Status:** Accepted.

## Context
A native program is the runtime library with an image after it (`0029`), so gdb and lldb saw one file without names, and `print_line` was the way to find out what a program does. People know these debuggers, and editors know them as well.

## Choice
- **One command, `asterion debug`** (`[PRG-76]`), which builds the program for a debugger and starts gdb, or lldb if there is no gdb. The program that it builds is in a temporary folder, together with the scripts, and is gone after the debugger ends. A flag of `asterion build` would leave files that nobody ships, and the person would have to know how to load the scripts.
- **gdb comes first**, because its scripts can do more: it can show the calls of a task that does not run as those of any code, and it speaks the protocol of editors itself since version 14. lldb gets what its scripts allow.
- **The program is built without optimization.** Each variable has a place in the frame of its function, and keeps its value until its block ends. The passes that let go of a value early, use an object again, or leave out copies do not run on them. Describing where the optimizer put each value would have lost some of them, and a debugger that says `<optimized out>` helps nobody.
- **The executable is an ordinary ELF file that is also one of ours.** The image stays after the start program, with the trailer at its end. For a debugger, the header of the file also names the image as three more parts that the system maps, and has sections with names, lines, and types. The runtime library sees that the image is there already. So a debugger needs no help to find the code, and a breakpoint can be set before the program runs. This is the second way out of `0029`, only for debugging: every other program has the form that it had.
- **DWARF 4 is written by hand** in `asterion-codegen-native/src/debug/`, about 1,500 lines, as it is a few tables with a fixed form. `gimli` can write it and is a part of Cranelift already, but its model of the entries would have been about as much code, and a direct dependency more. The feature `unwind` of `cranelift-codegen` is switched on, because it says how each function makes its frame. It brings no new package.
- **A value is a word, and the type says how to read it.** The debugger knows records, variants, and arrays from DWARF, so that `order.lines` works in expressions. Showing a value as the program writes it is done in Python, in one file for both debuggers.
- **Libraries are one line of a file without content.** The standard library and the runtime library are described as code that is in no file of the program, so a step passes over them, and lists of calls leave them out. `bt -no-filters` shows them in gdb.
- **All tasks run on one thread** while a program is debugged. With one for each core, a step would let other threads run on, and the calls of a task would move between them.
- **The runtime library lists the tasks**, through a function of the program that only a debugger calls. The scripts then read the frames of a task that waits from its stack.
- **The language server crate has the answer for an editor** when there is nothing to debug, because it already has the frames of such messages, and JSON.
- **Our extension for VS Code starts `asterion debug --dap`.** The extensions for C++ and for lldb each want their own settings, a build step before them, and the path of the scripts. An editor that speaks the protocol can use the same command.

## What it costs
Without `asterion debug`, a program has the same code as before. The header of the image has one word more, and the runtime library has the list of tasks for a debugger: `asterion-start-plain` grew from 3,565,376 to 3,573,568 bytes, and `asterion-start` from 10,297,872 to 10,306,064.

## What is not there
- **Changing a variable.** Its place in the frame is a copy, so a debugger that writes to it changes nothing.
- **Going to a task in lldb.** It lists the calls of a task that waits, without their variables: its scripts cannot give a thread other frames in the versions that systems have now.
- **Editors with lldb.** `lldb-dap` cannot load the scripts before it starts, in the same way in all versions.
- **Attaching to a program that runs**, and the memory of one that crashed: the programs of `asterion build` have no information for that. `std/inspect` says what a running program does (`0045`).
- **The binary of a program built for another machine.** The debugger starts the program here.

## Reconsider if
- People want to profile with `perf` and see names: the form of the file is there, and the tables of names alone are small.
- Programs without optimization are too slow to reach the place of a mistake.
