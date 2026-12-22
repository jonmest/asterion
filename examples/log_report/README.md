# log_report

Reads web server logs and prints their busiest paths, status counts, and p50/p99 times.

    asterion run --target native examples/log_report -- --help
    asterion run --target native examples/log_report -- --sample

Make a million-line log, then report on it:

    python3 examples/log_report/generate_log.py /tmp/server.log
    asterion run --target native examples/log_report -- --top 5 /tmp/server.log

A folder in place of a file stands for every `.log` file in it. `--save report.txt` replaces that file in one step instead of printing the report. The log for `--sample` is `src/sample.log`, which the program carries inside itself.

Each line is `METHOD path STATUS durationms`; lines that do not fit are skipped, paths are ordered by count then path, status counts by status, percentiles use nearest rank, and `asterion test examples/log_report` tests it.
