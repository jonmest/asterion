"""Compares dates, times, paths, ranges, and lists of the library with Python.

python3 model.py <asterion> <folder> [seed] [cases of each kind]
"""
import calendar
import datetime as dt
import fnmatch
import os
import posixpath
import random
import subprocess
import sys
import zoneinfo

EPOCH = dt.datetime(1970, 1, 1, tzinfo=dt.timezone.utc)
MICRO = dt.timedelta(microseconds=1)
NAMES = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"]
ZONES = ["UTC", "Europe/Stockholm", "America/New_York", "Asia/Kolkata", "Australia/Lord_Howe", "Pacific/Apia", "America/Santiago", "Asia/Kathmandu", "Africa/Monrovia", "Pacific/Kiritimati", "America/St_Johns", "Asia/Tehran", "Europe/Dublin", "Antarctica/Troll"]

chance = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 1)
COUNT = int(sys.argv[4]) if len(sys.argv) > 4 else 40
cases = []


def case(code, right):
    cases.append((code, right))


def text(value):
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"').replace("$", "\\$").replace("\n", "\\n") + '"'


def debug(value):
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, str):
        return text(value).replace("\\$", "$")
    if value is None:
        return "None"
    if isinstance(value, list):
        return "[" + ", ".join(debug(item) for item in value) + "]"
    if isinstance(value, dt.date):
        return value.isoformat()
    return str(value)


def some(value):
    return "None" if value is None else "Some(%s)" % debug(value)


def day(low=1, high=9999):
    pick = chance.random()
    if pick < 0.5:
        low, high = max(low, 1890), min(high, 2110)
    return dt.date.fromordinal(chance.randint(dt.date(low, 1, 1).toordinal(), dt.date(high, 12, 31).toordinal()))


def near():
    """A day at the end or the start of a month or a year."""
    first = day().replace(day=1)
    return first + dt.timedelta(days=chance.randint(-2, 2)) if 2 < first.year < 9998 else first


def ast(date):
    return 'Date.new(%d, %d, %d).expect("a date")' % (date.year, date.month, date.day)


def months(date, count):
    all_months = date.year * 12 + date.month - 1 + count
    year, month = all_months // 12, all_months % 12 + 1
    if not 1 <= year <= 9999:
        return None
    return dt.date(year, month, min(date.day, calendar.monthrange(year, month)[1]))


def dates():
    for _ in range(COUNT):
        date, other = chance.choice([day, near])(), chance.choice([day, near])()
        case("%s.weekday()" % ast(date), NAMES[date.weekday()])
        year, week, _ = date.isocalendar()
        case("%s.week()" % ast(date), "Week { year: %d, number: %d }" % (year, week))
        case("%s.quarter()" % ast(date), str((date.month - 1) // 3 + 1))
        case("%s.days_since(%s)" % (ast(date), ast(other)), str((date - other).days))
        count = chance.randint(-40, 40)
        moved = months(date, count)
        if moved:
            case("%s.plus_months(%d)" % (ast(date), count), moved.isoformat())
        moved = months(date, count * 12)
        if moved:
            case("%s.plus_years(%d)" % (ast(date), count), moved.isoformat())
        if 3 < date.year < 9990:
            monday = date - dt.timedelta(days=date.weekday())
            case("%s.first_of_week()" % ast(date), monday.isoformat())
            wanted = chance.randint(0, 6)
            case("%s.on_or_after(%s)" % (ast(date), NAMES[wanted]), (date + dt.timedelta(days=(wanted - date.weekday()) % 7)).isoformat())
            case("%s.on_or_before(%s)" % (ast(date), NAMES[wanted]), (date - dt.timedelta(days=(date.weekday() - wanted) % 7)).isoformat())
            number = chance.choice([0, 1, 26, 52, 53, 54])
            try:
                right = "Ok(%s)" % dt.date.fromisocalendar(date.year, number, wanted + 1).isoformat()
            except ValueError:
                right = "Err(TimeError"
            case("Date.from_week(Week { year: %d, number: %d }, day: %s)" % (date.year, number, NAMES[wanted]), right)
        case("%s.last_of_month()" % ast(date), date.replace(day=calendar.monthrange(date.year, date.month)[1]).isoformat())
        case("%s.first_of_quarter()" % ast(date), date.replace(month=(date.month - 1) // 3 * 3 + 1, day=1).isoformat())
        later, earlier = max(date, other), min(date, other)
        whole = later.year - earlier.year
        # The 29th of February has its day on the 28th in other years, as `plus_years` says.
        if months(earlier, whole * 12) > later:
            whole -= 1
        case("%s.years_since(%s)" % (ast(later), ast(earlier)), str(whole))
        shown = date.strftime("%A, %d %B %Y|%a %b|%j")
        shown = "%s, %02d %s %04d %s %s %d/%d" % (NAMES[date.weekday()], date.day, calendar.month_name[date.month], date.year, NAMES[date.weekday()][:3], calendar.month_abbr[date.month], date.day, date.month)
        pattern = 'pattern"${WeekdayName}, ${Day} ${MonthName} ${Year} ${WeekdayShort} ${MonthShort} ${DayNumber}/${MonthNumber}"'
        case("%s.format(%s)" % (ast(date), pattern), debug(shown))
        case("Date.parse_as(%s, %s)" % (text(shown), pattern), "Ok(%s)" % date.isoformat())


def clock():
    return dt.time(chance.randint(0, 23), chance.choice([0, 0, 15, 30, 59, chance.randint(0, 59)]), chance.choice([0, 59, 30]))


def micros(moment):
    return (moment - EPOCH) // MICRO


def changes(zone):
    """A day beside a change of the clocks, by looking for one."""
    start = dt.datetime(chance.randint(1950, 2036), 1, 1, tzinfo=dt.timezone.utc)
    found = []
    before = start.astimezone(zone).utcoffset()
    for hour in range(0, 366 * 24, 6):
        moment = start + dt.timedelta(hours=hour)
        offset = moment.astimezone(zone).utcoffset()
        if offset != before:
            found.append(moment)
            before = offset
    if not found:
        return None
    return chance.choice(found)


def moments_of(shown, zone):
    """Every moment that the clocks of the zone show so, from the offsets around it."""
    naive = shown.replace(tzinfo=dt.timezone.utc)
    offsets = {(naive + dt.timedelta(hours=hours)).astimezone(zone).utcoffset() for hours in range(-30, 31, 1)}
    found = []
    for offset in offsets:
        moment = naive - offset
        if moment.astimezone(zone).replace(tzinfo=None) == shown:
            found.append(moment)
    return sorted(found)


def zones():
    for name in ZONES:
        zone = zoneinfo.ZoneInfo(name)
        made = 'Zone.parse("%s").expect("a zone")' % name
        for _ in range(COUNT // 2):
            changed = changes(zone)
            if changed is None or chance.random() < 0.2:
                near_change = dt.datetime(chance.randint(1960, 2036), chance.randint(1, 12), chance.randint(1, 28), tzinfo=dt.timezone.utc)
            else:
                near_change = changed
            moment = near_change + dt.timedelta(minutes=chance.randint(-24 * 60, 24 * 60), seconds=chance.choice([0, 1, 59]))
            local = moment.astimezone(zone).replace(tzinfo=None)
            case("Time.from_unix_micros(%d).to_local(%s)" % (micros(moment), made), local.isoformat())
            case("%s.offset_seconds(Time.from_unix_micros(%d))" % (made, micros(moment)), str(int(moment.astimezone(zone).utcoffset().total_seconds())))
            if changed is None:
                shown = local
            else:
                shown = (changed.astimezone(zone).replace(tzinfo=None) + dt.timedelta(minutes=chance.randint(-300, 120))).replace(second=0)
            written = '%s.at(TimeOfDay.new(%d, %d, second: %d).expect("a time"))' % (ast(shown.date()), shown.hour, shown.minute, shown.second)
            found = moments_of(shown, zone)
            case("%s.to_times(%s).map(fn(one) one.to_unix_micros())" % (written, made), debug([micros(one) for one in found]))
            if found:
                usual, earlier, later = found[0], found[0], found[-1]
            else:
                # The clocks jump over it: PEP 495 gives both sides with `fold`.
                one = shown.replace(tzinfo=zone, fold=0).astimezone(dt.timezone.utc)
                two = shown.replace(tzinfo=zone, fold=1).astimezone(dt.timezone.utc)
                usual, earlier, later = max(one, two), min(one, two), max(one, two)
            for word, right in (("Usual", usual), ("Earlier", earlier), ("Later", later)):
                case("%s.to_time(%s, at_change: %s).to_unix_micros()" % (written, made, word), str(micros(right)))
            start = dt.datetime.combine(shown.date(), dt.time())
            # Monrovia went on by 44 minutes and a half.
            for half in range(0, 24 * 120):
                begins = moments_of(start + dt.timedelta(seconds=30 * half), zone)
                if begins:
                    break
            # Samoa left out a whole day.
            if begins:
                case("%s.start_of_day(%s).to_unix_micros()" % (ast(shown.date()), made), str(micros(begins[0])))


def paths():
    pieces = ["a", "b", "..", ".", "", "c.txt", ".profile", "a.tar.gz", "x.", "d e"]
    for _ in range(COUNT * 6):
        one = "/".join(chance.choice(pieces) for _ in range(chance.randint(1, 5)))
        two = "/".join(chance.choice(pieces) for _ in range(chance.randint(1, 4)))
        normal = posixpath.normpath(one)
        normal = "/" + normal.lstrip("/") if normal.startswith("//") else normal
        case("paths.normalize(%s)" % text(one), debug(normal))
        joined = (one.rstrip("/") + "/" + two.lstrip("/"))
        case("paths.normalize(paths.join(%s, %s))" % (text(one), text(two)), debug(posixpath.normpath(joined).replace("//", "/") if one else posixpath.normpath(two.lstrip("/") or ".")))
        if one.startswith("/") == two.startswith("/"):
            under = [part for part in posixpath.normpath(two).split("/") if part == ".."]
            above = [part for part in posixpath.normpath(one).split("/") if part == ".."]
            if len(under) <= len(above):
                case("paths.relative(%s, %s)" % (text(one), text(two)), some(posixpath.relpath("/r/s/t/u/v/" + one if not one.startswith("/") else one, "/r/s/t/u/v/" + two if not two.startswith("/") else two)))


def ranges():
    for _ in range(COUNT * 4):
        low, high = chance.randint(-6, 12), chance.randint(-6, 12)
        closed = chance.random() < 0.5
        code = "(%s%s%s)" % (low if low >= 0 else "(%d)" % low, "..=" if closed else "..", high if high >= 0 else "(%d)" % high)
        right = list(range(low, high + (1 if closed else 0)))
        for _ in range(chance.randint(0, 4)):
            if chance.random() < 0.5:
                code, right = code + ".reverse()", right[::-1]
            else:
                step = chance.randint(1, 4)
                code, right = code + ".step_by(%d)" % step, right[::step]
        case(code + ".to_array()", debug(right))
        case(code + ".len()", str(len(right)))
        case(code + ".last()", some(right[-1] if right else None))
        case(code + ".first()", some(right[0] if right else None))
        case(code + ".is_empty()", debug(not right))
        number = chance.randint(-8, 14)
        case(code + ".contains(%d)" % number, debug(number in right))
        case(code + ".map(fn(one) one * 2)", debug([one * 2 for one in right]))
        case("Stream.from_items(%s).to_array()" % code, some(right))
    for kind, low, high in (("u8", 0, 255), ("i8", -128, 127)):
        for _ in range(COUNT):
            first, last = chance.choice([low, low + 1, high - 3, high]), chance.choice([high, high - 1, low + 2])
            step = chance.choice([1, 2, 7, 100, 255, 300])
            right = list(range(first, last + 1))
            code = "((%d%s)..=(%d%s))" % (first, kind, last, kind)
            if chance.random() < 0.5:
                code, right = code + ".reverse()", right[::-1]
            case(code + ".step_by(%d).to_array()" % step, debug(right[::step]))
            case(code + ".step_by(%d).reverse().to_array()" % step, debug(right[::step][::-1]))


def streams():
    """A stream through several steps, against lists of Python."""
    for _ in range(COUNT * 5):
        items = [chance.randint(0, 9) for _ in range(chance.choice([0, 1, 2, 5, 12]))]
        code, right = "Stream.from_items(%s)" % (debug(items) if items else "empty()"), list(items)
        for _ in range(chance.randint(1, 5)):
            step = chance.randint(0, 8)
            number = chance.randint(0, 6)
            if step == 0:
                code, right = code + ".map(fn(one) one + %d)" % number, [one + number for one in right]
            elif step == 1:
                code, right = code + ".filter(fn(one) one %% 3 != %d)" % (number % 3), [one for one in right if one % 3 != number % 3]
            elif step == 2:
                code, right = code + ".take(%d)" % number, right[:number]
            elif step == 3:
                code, right = code + ".skip(%d)" % number, right[number:]
            elif step == 4:
                code, right = code + ".take_while(fn(one) one != %d)" % number, right[:right.index(number)] if number in right else right
            elif step == 5:
                code, right = code + ".enumerate().map(fn((at, one)) at.to_i32() * one)", [at * one for at, one in enumerate(right)]
            elif step == 6:
                code, right = code + ".flat_map(fn(one) Array.repeat(one, (one %% %d).to_usize()))" % (number + 1), [one for one in right for _ in range(one % (number + 1))]
            elif step == 7:
                other = [chance.randint(0, 9) for _ in range(chance.randint(0, 6))]
                written = debug(other) if other else "empty()"
                if chance.random() < 0.5:
                    code, right = code + ".concat(Stream.from_items(%s))" % written, right + other
                else:
                    code, right = code + ".zip(Stream.from_items(%s)).map(fn((one, two)) one * 10 + two)" % written, [one * 10 + two for one, two in zip(right, other)]
            else:
                size = number + 1
                code, right = code + ".chunks(%d).map(fn(some) some.sum())" % size, [sum(right[at:at + size]) for at in range(0, len(right), size)]
        case(code + ".to_array()", some(right))


def main():
    asterion, folder = sys.argv[1], sys.argv[2]
    os.makedirs(folder, exist_ok=True)
    is_good = True
    for make in (dates, zones, paths, ranges, streams):
        make()
    head = """import std/core/stream with Stream
import std/system/paths
import std/time with AtChange, Date, DatePart, LocalDateTime, Time, TimeOfDay, Week, Weekday, Zone, pattern

fn empty() -> Array[i32] { [] }

fn check(number: i32, found: String, right: String) -> Unit does Console {
  if found != right && !(right == "Err(TimeError" && found.starts_with(right)) { print_line("${number}|${found}") }
}

"""
    path = os.path.join(folder, "model.ast")
    parts = [cases[at:at + 100] for at in range(0, len(cases), 100)]
    with open(path, "w") as file:
        file.write(head)
        for number, part in enumerate(parts):
            file.write("fn part_%d() -> Unit does Console {\n" % number)
            for at, (code, right) in enumerate(part):
                file.write("  check(%d, (%s).debug(), %s)\n" % (number * 100 + at, code, text(right)))
            file.write("}\n")
        file.write("fn main() {\n%s  print_line(\"done\")\n}\n" % "".join("  part_%d()\n" % number for number in range(len(parts))))
    for target in ("native", "browser"):
        done = subprocess.run([asterion, "run", "--target", target, path], capture_output=True, text=True)
        lines = done.stdout.strip().split("\n")
        print(target, len(cases), "cases,", len(lines) - 1, "different, exit", done.returncode)
        if done.returncode:
            print(done.stderr[:3000])
        is_good = is_good and done.returncode == 0 and len(lines) == 1
        for line in lines[:-1][:12]:
            at, found = line.split("|", 1)
            print("  ", cases[int(at)][0], "\n      found", found, "\n      right", cases[int(at)][1])
    sys.exit(0 if is_good else 1)


main()
