# word_count

A command line version of `wc`: it counts lines, words, and bytes.

Run it with files, or with no files to read standard input:

    asterion run examples/word_count -- README.md src/main.ast
    echo "one two" | asterion run examples/word_count

Flags `-l`, `-w`, and `-c` choose columns; `asterion test examples/word_count` tests it. Missing files print to standard error and exit with code 1.
