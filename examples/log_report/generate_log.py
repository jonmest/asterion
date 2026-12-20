#!/usr/bin/env python3
"""Write a deterministic web server log for examples/log_report.

Usage: generate_log.py [file] [lines]

Each line is: METHOD path STATUS durationms. With no file it writes standard output.
The default is 1,000,000 lines.
"""

import random
import sys


def main() -> None:
    count = int(sys.argv[2]) if len(sys.argv) > 2 else 1_000_000
    out = open(sys.argv[1], "w", encoding="utf-8") if len(sys.argv) > 1 else sys.stdout
    random.seed(20261220)
    paths = [
        ("/", 180),
        ("/index.html", 90),
        ("/api/notes/list", 140),
        ("/api/notes/add", 70),
        ("/api/notes/change", 40),
        ("/api/notes/remove", 20),
        ("/api/notes/stats", 30),
        ("/api/orders/place", 25),
        ("/api/orders/placed", 35),
        ("/api/stock/reserve", 25),
        ("/api/stock/left", 20),
        ("/books/1", 45),
        ("/books/2", 35),
        ("/books/3", 25),
        ("/books/4", 15),
        ("/books/5", 10),
        ("/health", 50),
        ("/login", 12),
        ("/logout", 8),
        ("/favicon.ico", 25),
    ]
    weights = [weight for _, weight in paths]
    statuses = [(200, 820), (201, 50), (204, 20), (301, 15), (302, 35), (400, 20), (404, 35), (500, 5)]
    status_weights = [weight for _, weight in statuses]
    try:
        for _ in range(count):
            path = random.choices(paths, weights)[0][0]
            status = random.choices(statuses, status_weights)[0][0]
            method = "POST" if path.startswith("/api/") and random.random() < 0.6 else "GET"
            duration = min(2000, int(random.expovariate(1.0 / 25.0)))
            out.write(f"{method} {path} {status} {duration}ms\n")
    finally:
        if out is not sys.stdout:
            out.close()


if __name__ == "__main__":
    main()
