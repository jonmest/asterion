"""Writes changes.txt and links.txt from a release of the time zone database.

zic -b fat -d out africa antarctica asia australasia backward etcetera europe factory \
    northamerica southamerica
python3 make.py <version> out <folder with the source of the release>
"""

import datetime
import pathlib
import sys
import zoneinfo

version, compiled, source = sys.argv[1], pathlib.Path(sys.argv[2]), pathlib.Path(sys.argv[3])
here = pathlib.Path(__file__).parent
FILES = "africa antarctica asia australasia backward etcetera europe factory northamerica southamerica"
START = datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc)


def offset(zone, seconds):
    moment = START + datetime.timedelta(seconds=seconds)
    return round(moment.astimezone(zone).utcoffset().total_seconds())


def change(zone, low, high):
    """The first second after `low` with the offset of `high`."""
    old = offset(zone, low)
    while high - low > 1:
        middle = (low + high) // 2
        if offset(zone, middle) == old:
            low = middle
        else:
            high = middle
    return high


def changes(zone):
    """The offset at the start of 1850, and each change up to the end of 2060."""
    step = 86400 * 2
    end = int(datetime.datetime(2061, 1, 1, tzinfo=datetime.timezone.utc).timestamp())
    at = int(datetime.datetime(1850, 1, 1, tzinfo=datetime.timezone.utc).timestamp())
    found = [str(offset(zone, at))]
    while at < end:
        after = min(at + step, end)
        while offset(zone, at) != offset(zone, after):
            place = change(zone, at, after)
            found.append(f"{place}:{offset(zone, place)}")
            at = place
        at = after
    return " ".join(found)


links, names = [], []
for file in FILES.split():
    for line in (source / file).read_text().splitlines():
        words = line.split("#")[0].split()
        if words[:1] == ["Link"]:
            links.append((words[2], words[1]))
        elif words[:1] == ["Zone"]:
            names.append(words[1])

head = f"# Made by make.py from tzdata{version}, which is in the public domain, with zoneinfo of Python.\n"
with open(here / "changes.txt", "w") as out:
    out.write(head + "# A zone, the seconds that it is ahead of UTC in 1850, and each change until 2060.\n")
    for name in sorted(names):
        with open(compiled / name, "rb") as file:
            out.write(f"{name} {changes(zoneinfo.ZoneInfo.from_file(file))}\n")
with open(here / "links.txt", "w") as out:
    out.write(head + "# A name, and the zone that it is another name of.\n")
    for name, target in sorted(links):
        out.write(f"{name} {target}\n")
