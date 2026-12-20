# log_report

Reads a web server log and prints its ten busiest paths, status counts, and p50/p99 times.

Make a million-line log, then report on it:

    python3 examples/log_report/generate_log.py /tmp/server.log
    asterion run examples/log_report -- /tmp/server.log

Each line is `METHOD path STATUS durationms`; lines that do not fit are skipped, paths are ordered by count then path, status counts by status, percentiles use nearest rank, and `asterion test examples/log_report` tests it.
