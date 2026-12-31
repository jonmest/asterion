"""Keeps programs that are made by chance from taking all memory of the machine: one of them took 24 GB.

A limit of addresses (`RLIMIT_AS`) is no way to do that. The allocator of the runtime library reserves 64 GiB of
addresses, and a program that does not get them runs on `malloc` instead, so its own allocator was never tested. A limit
of data (`RLIMIT_DATA`) counts what is reserved as well. What counts memory is a control group, and `systemd-run` makes
one without rights of an administrator where the user has a session.

On a machine without such a session, `limited()` says so and goes on without a limit. A machine of GitHub may be one:
nobody could try it from here, and it is thrown away after the run, so a program that takes everything harms nobody
there. What was said is in the output of the run.
"""
import os
import subprocess
import sys

# When memory is short, the system ends the program that uses the most, and not the script around it.
SCOPE = ["systemd-run", "--user", "--scope", "--quiet", "-p", "MemoryMax=8G", "-p", "MemorySwapMax=0", "-p", "OOMPolicy=continue"]
INSIDE = "ASTERION_CHANCE_HAS_LIMIT"


def limited():
    """Starts the script again with a limit of 8 GiB for all that it runs together, if it has none yet."""
    if INSIDE in os.environ:
        if limit() is None:
            print("no limit of memory: the control group of this script has none", file=sys.stderr, flush=True)
        return
    os.environ[INSIDE] = "yes"
    try:
        tried = subprocess.run([*SCOPE, "true"], capture_output=True, text=True, timeout=30)
        problem = tried.stderr.strip() if tried.returncode else None
    except (OSError, subprocess.TimeoutExpired) as error:
        problem = str(error)
    if problem is None:
        os.execvp(SCOPE[0], [*SCOPE, sys.executable, *sys.orig_argv[1:]])
    print("no limit of memory: %s" % problem, file=sys.stderr, flush=True)


def limit():
    """The bytes that the control group of this process may use, or `None` if there is no limit."""
    try:
        with open("/proc/self/cgroup") as file:
            group = next(line.strip()[3:] for line in file if line.startswith("0::"))
        with open("/sys/fs/cgroup%s/memory.max" % group) as file:
            bytes_ = file.read().strip()
    except (OSError, StopIteration):
        return None
    return int(bytes_) if bytes_.isdigit() else None
