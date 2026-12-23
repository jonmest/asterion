"""Writes cases.txt from the conformance runner of protobuf, which sends each case to a program that
answers. Here that is this file, with the protobuf package for Python, and it writes down both.

The runner is `conformance_test_runner` of protobuf 21.12, built with `cmake
-Dprotobuf_BUILD_CONFORMANCE=ON`, whose list of sources lacks `text_format_conformance_suite.cc` and
`conformance_test_main.cc`. `all.pb` is what `protoc --include_imports --descriptor_set_out` makes
of `conformance.proto` and the two files in this folder.

conformance_test_runner --enforce_recommended --verbose ./answer > run.log 2>&1
python3 make.py run.log <the first file recorded.*>

`answer` is a program that runs `python3 make.py answer all.pb recorded.$$`. All cases with JSON and
bytes have to pass, or the package for Python is not the one to compare with.
"""

import json
import pathlib
import re
import struct
import sys


def answer(kinds, request):
    from google.protobuf import json_format

    response = kinds("conformance.ConformanceResponse")()
    if request.message_type == "conformance.FailureSet":
        response.protobuf_payload = b""
        return response
    given, wanted = request.WhichOneof("payload"), request.requested_output_format
    if given not in ("protobuf_payload", "json_payload") or wanted not in (1, 2):
        response.skipped = "only JSON and bytes"
        return response
    message = kinds(request.message_type)()
    try:
        if given == "protobuf_payload":
            message.ParseFromString(request.protobuf_payload)
        else:
            json_format.Parse(request.json_payload, message, request.test_category == 3, kinds.pool)
    except Exception as problem:
        response.parse_error = str(problem)
        return response
    try:
        if wanted == 1:
            response.protobuf_payload = message.SerializeToString(deterministic=True)
        else:
            response.json_payload = json_format.MessageToJson(message, descriptor_pool=kinds.pool)
    except Exception as problem:
        response.serialize_error = str(problem)
    return response


def record(descriptors, recorded):
    from google.protobuf import descriptor_pb2, descriptor_pool, message_factory

    pool = descriptor_pool.DescriptorPool()
    for file in descriptor_pb2.FileDescriptorSet.FromString(pathlib.Path(descriptors).read_bytes()).file:
        pool.Add(file)

    def kinds(name):
        return message_factory.GetMessageClass(pool.FindMessageTypeByName(name))

    kinds.pool = pool
    given, taken = sys.stdin.buffer, sys.stdout.buffer
    with open(recorded, "w") as log:
        while len(size := given.read(4)) == 4:
            request = kinds("conformance.ConformanceRequest").FromString(given.read(struct.unpack("<I", size)[0]))
            response = answer(kinds, request)
            parts = []
            for message, field in (request, "payload"), (response, "result"):
                kind = message.WhichOneof(field)
                value = getattr(message, kind) if kind else b""
                parts += [kind, (value.encode() if isinstance(value, str) else value).hex()]
            settings = [request.requested_output_format, request.message_type, request.test_category]
            log.write(json.dumps(parts + settings) + "\n")
            content = response.SerializeToString()
            taken.write(struct.pack("<I", len(content)) + content)
            taken.flush()


def write(run, recorded):
    text = pathlib.Path(run).read_text(errors="replace")
    names = re.findall(r"^conformance test: name=(\S+), request=", text, re.M)
    lines = [
        "# Made by make.py from the conformance tests of protobuf 21.12: the name of a case, the form of",
        "# what goes in and of what comes out, the message, whether unknown names in JSON are left out,",
        "# what goes in, and what has to come out by protobuf 7.36.1 for Python, or `refused`. Bytes are",
        "# hexadecimal digits, and `-` is none.",
    ]
    forms = {"protobuf_payload": "binary", "json_payload": "json", 1: "binary", 2: "json"}
    for name, line in zip(names, open(recorded)):
        given, content, result, made, wanted, message, category = json.loads(line)
        if message == "conformance.FailureSet" or result == "skipped":
            continue
        right = "refused" if result.endswith("_error") else made or "-"
        unknown = "ignore" if category == 3 else "refuse"
        kind = message.split(".")[1]
        lines.append(f"{name} {forms[given]} {forms[wanted]} {kind} {unknown} {content or '-'} {right}")
    pathlib.Path(__file__).with_name("cases.txt").write_text("\n".join(lines) + "\n")


if sys.argv[1] == "answer":
    record(*sys.argv[2:4])
else:
    write(*sys.argv[1:3])
