# word_count

A command line version of `wc`: it counts lines, words, and bytes.

    asterion run examples/word_count -- --help
    asterion run examples/word_count -- -lw README.md AGENTS.md
    echo "one two" | asterion run examples/word_count

Its options are the record `Options`, which `std/system/args` reads and makes the help from. A file that cannot be read is an error on the standard error and gives the exit code 1; a wrong option gives 2. `asterion test examples/word_count` tests it.
