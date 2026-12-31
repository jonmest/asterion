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


# Numbers where a digit is carried or borrowed from one part of seven digits to the next, where a guess
# in the long division is too large, and halves.
EDGES = ["0", "1", "-1", "0.5", "-2.5", "9999999", "10000000", "-10000001", "0.0000001", "99999999999999",
         "100000000000000", "49999995000000", "-0.00000005", "99999989999999.9999999",
         "5000000000000000000001", "123456789012345678901234567890.123456789"]


def results(first, second, places):
    a, b = decimal.Decimal(first), decimal.Decimal(second)
    return {
        "add": lambda: plain(a + b),
        "sub": lambda: plain(a - b),
        "mul": lambda: plain(a * b),
        "div": lambda: plain(rounded(a / b, places)) if b else "None",
        "round": lambda: format(rounded(a, places) + 0, "f").replace("-0", "0", 1)
        if rounded(a, places) == 0 else format(rounded(a, places), "f"),
        "compare": lambda: "less" if a < b else "equal" if a == b else "greater",
        "f64": lambda: struct.pack(">d", float(first) + 0.0).hex(),
    }


lines = ["# Made by make.py. The operation, two numbers, how many places, and the result."]
for index in range(4000):
    most = 45 if index % 10 == 0 else 12
    first, second, places = number(most), number(most), chance.randint(0, 12)
    if index % 25 == 0:
        second = plain(-decimal.Decimal(first))
    if index % 25 == 1:
        first = plain(decimal.Decimal(second) * chance.randint(-5, 5))
    operation = ["add", "sub", "mul", "div", "round", "compare", "f64"][index % 7]
    result = results(first, second, places)[operation]()
    lines.append(f"{operation} {first} {second} {places} {result}")
for first in EDGES:
    for second in EDGES:
        for operation in ["add", "sub", "mul", "div", "compare"]:
            places = 8 if operation == "div" else 0
            result = results(first, second, places)[operation]()
            lines.append(f"{operation} {first} {second} {places} {result}")
    for places in range(9):
        lines.append(f"round {first} 0 {places} {results(first, '0', places)['round']()}")
    lines.append(f"f64 {first} 0 0 {results(first, '0', 0)['f64']()}")


def at_the_border():
    """A number whose digits just fit one number of 64 bits, or just do not: `Decimal` keeps up to 18 so."""
    length = chance.choice([1, 9, 10, 16, 17, 18, 18, 19, 19, 20, 22])
    digits = chance.choice([
        "".join(chance.choice("0123456789") for _ in range(length)),
        "".join(chance.choice("0599") for _ in range(length)),
        "9" * length,
        "1" + "0" * (length - 1),
        str(chance.choice([10**18, 5 * 10**17, 2**63, 2**53, 3037000499]) + chance.randint(-1, 1)),
    ])
    places = chance.choice([0, 0, 1, 2, 9, 17, 18, 19, 25])
    digits = digits.rjust(places + 1, "0")
    text = digits[:len(digits) - places] + ("." + digits[len(digits) - places:] if places else "")
    return ("-" if chance.random() < 0.4 else "") + text


for index in range(3500):
    first, second, places = at_the_border(), at_the_border(), chance.choice([0, 1, 2, 17, 18, 19, 25])
    if index % 25 == 0:
        second = plain(-decimal.Decimal(first))
    operation = ["add", "sub", "mul", "div", "round", "compare", "f64"][index % 7]
    result = results(first, second, places)[operation]()
    lines.append(f"{operation} {first} {second} {places} {result}")
pathlib.Path(__file__).with_name("python.txt").write_text("\n".join(lines) + "\n")
