# repositories

Shows for each folder with a Git repository its branch, how many files are changed, and the last commit. It asks `git`, which it runs with `std/system/processes`.

    asterion run examples/repositories -- . ../another

A folder that `git` cannot read gives its message on the standard error and the exit code 1, after the other folders. `asterion test examples/repositories` tests it with answers in the place of `git`.
