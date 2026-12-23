"""Writes python.txt: exact sums, products, and quotients by chance, with the results of `decimal`
of Python, which the General Decimal Arithmetic tests check. Run it with `python3 make.py`."""

import decimal
import pathlib
import random
import struct

decimal.getcontext().prec = 2000
chance = random.Random(13)


def number(most):
    digits = "".join(chance.choice("0123456789" if chance.random() < 0.7 else "09")
                     for _ in range(chance.randint(1, most)))
    point = chance.randint(0, len(digits) - 1)
    text = digits[:len(digits) - point] + ("." + digits[len(digits) - point:] if point else "")
    return ("-" if chance.random() < 0.4 else "") + text


def plain(value):
    """The shortest text without an exponent. Zero has no sign."""
    text = format(value, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def rounded(value, places):
    return value.quantize(decimal.Decimal(1).scaleb(-places), decimal.ROUND_HALF_UP)


lines = ["# Made by make.py. The operation, two numbers, how many places, and the result."]
for index in range(4000):
    most = 45 if index % 10 == 0 else 12
    first, second, places = number(most), number(most), chance.randint(0, 12)
    if index % 25 == 0:
        second = plain(-decimal.Decimal(first))
    if index % 25 == 1:
        first = plain(decimal.Decimal(second) * chance.randint(-5, 5))
    a, b = decimal.Decimal(first), decimal.Decimal(second)
    operation = ["add", "sub", "mul", "div", "round", "compare", "f64"][index % 7]
    result = {
        "add": lambda: plain(a + b),
        "sub": lambda: plain(a - b),
        "mul": lambda: plain(a * b),
        "div": lambda: plain(rounded(a / b, places)) if b else "None",
        "round": lambda: format(rounded(a, places) + 0, "f").replace("-0", "0", 1)
        if rounded(a, places) == 0 else format(rounded(a, places), "f"),
        "compare": lambda: "less" if a < b else "equal" if a == b else "greater",
        "f64": lambda: struct.pack(">d", float(first) + 0.0).hex(),
    }[operation]()
    lines.append(f"{operation} {first} {second} {places} {result}")
pathlib.Path(__file__).with_name("python.txt").write_text("\n".join(lines) + "\n")
