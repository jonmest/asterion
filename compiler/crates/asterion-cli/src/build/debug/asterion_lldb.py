"""Shows a program written in Asterion in lldb (PRG-76). `asterion debug` loads it."""

import os
import sys

import lldb

sys.path.insert(0, os.path.dirname(__file__))
import asterion_values as values

# What the functions that the program does not have itself start with
# (`asterion-codegen-native/src/debug/describe.rs`, `asterion-mir-lower/src/names.rs`).
NOT_CODE = "the "
PANICKED, TASKS = "the library's stop after a panic", "the library's list of tasks"
# What lldb calls the types of numbers by itself.
NAMES = {
    lldb.eBasicTypeBool: "Bool", lldb.eBasicTypeChar32: "Char", lldb.eBasicTypeFloat: "f32",
    lldb.eBasicTypeDouble: "f64", lldb.eBasicTypeLong: "i64", lldb.eBasicTypeUnsignedLong: "u64",
}


class Lldb:
    """What `values` needs of lldb."""

    def read(self, address, size):
        if not size:
            return b""
        error = lldb.SBError()
        data = self.process.ReadMemory(address, size, error)
        if not error.Success():
            raise values.Missing()
        return data

    def kind(self, ty):
        name = ty.GetName()
        if ty.GetTypeClass() == lldb.eTypeClassTypedef:
            to = ty.GetTypedefedType()
            # The name of an address counts as an address for lldb too.
            if to.GetTypeClass() == lldb.eTypeClassTypedef or not to.IsPointerType():
                return values.Kind(name, "wrapper", inner=to)
            of = to.GetPointeeType()
            is_union = of.GetTypeClass() == lldb.eTypeClassUnion
            return values.object_kind(name, is_union, lambda ty=of: fields_of(ty), lambda ty: ty.GetArrayElementType())
        if ty.GetTypeClass() == lldb.eTypeClassStruct:
            return values.structure_kind(name, fields_of(ty))
        return values.number_kind(NAMES.get(ty.GetBasicType(), name), ty.GetByteSize())

    def function(self, address):
        place = self.process.GetTarget().ResolveLoadAddress(address)
        function = place.GetFunction()
        if not function.IsValid():
            return None, None
        line = function.GetStartAddress().GetLineEntry()
        return function.GetName(), f"{line.GetFileSpec().GetFilename()}:{line.GetLine()}"


def fields_of(ty):
    fields = [ty.GetFieldAtIndex(position) for position in range(ty.GetNumberOfFields())]
    return [(field.GetName(), field.GetType(), field.GetOffsetInBytes()) for field in fields]


def summary(value, _session):
    """The text of a value, after its name."""
    values.host.process = value.GetProcess()
    address = value.GetLoadAddress()
    if address == lldb.LLDB_INVALID_ADDRESS:
        # The result of an expression is only in lldb.
        data = value.GetData()
        content = data.ReadRawData(lldb.SBError(), 0, min(data.GetByteSize(), 8))
        return values.show(value.GetType(), int.from_bytes(content, "little"))
    return values.show(value.GetType(), values.word_at(address))


def is_code(frame):
    name = frame.GetFunctionName() or NOT_CODE
    return frame.GetLineEntry().IsValid() and not name.startswith(NOT_CODE)


def panicked(frame, _location, _session):
    """The program stopped after a panic: shows the code that panicked."""
    values.host.process = frame.GetThread().GetProcess()
    names = ("x0", "x1") if frame.FindRegister("x0").IsValid() else ("rdi", "rsi")
    address, size = (frame.FindRegister(name).GetValueAsUnsigned() for name in names)
    print(f"The program panicked: {values.host.read(address, size).decode()}")
    for frame in frame.GetThread():
        if is_code(frame):
            frame.GetThread().SetSelectedFrame(frame.GetFrameID())
            break
    return True


class StepOn:
    """A step that ends in a library, as after a function that `map` called, goes on until it is in
    the code of the program again."""

    def __init__(self, _target, _settings, _session):
        pass

    def handle_stop(self, context, _stream):
        thread = context.GetThread()
        if thread.GetStopReason() == lldb.eStopReasonPlanComplete and not is_code(thread.GetFrameAtIndex(0)):
            outer = next((frame for frame in thread if is_code(frame)), None)
            if outer:
                thread.StepOutOfFrame(thread.GetFrameAtIndex(outer.GetFrameID() - 1))
        return True


def tasks_of(process):
    """What the runtime library says about each task. It runs a function of the program for it."""
    target = process.GetTarget()
    found = target.FindFunctions(TASKS)
    if not process.IsValid() or not found.GetSize():
        return []
    address = found[0].GetFunction().GetStartAddress().GetLoadAddress(target)
    options = lldb.SBExpressionOptions()
    options.SetTryAllThreads(False)
    options.SetIgnoreBreakpoints(True)
    text = process.GetSelectedThread().GetFrameAtIndex(0).EvaluateExpression(
        f"((unsigned long (*)()){address})()", options).GetValueAsUnsigned()
    values.host.process = process
    data = values.host.read(text + values.FIELDS, values.word_at(text + values.LENGTH))
    lines = [line.split("\t") for line in data.decode().splitlines()]
    return [(int(number), int(thread), int(base), int(after), does) for number, thread, base, after, does in lines]


def calls_of(process, base, after):
    """The code of the program that a task waits in, the innermost first."""
    target = process.GetTarget()
    try:
        while base and after:
            # The call is before the address that it comes back to.
            place = target.ResolveLoadAddress(after - 1)
            name, line = place.GetFunction().GetName() or NOT_CODE, place.GetLineEntry()
            if not name.startswith(NOT_CODE) and line.IsValid():
                yield f"{name} at {line.GetFileSpec().GetFilename()}:{line.GetLine()}"
            base, after = values.word_at(base), values.word_at(base + 8)
    except values.Missing:
        return


def tasks(debugger, argument, result, _session):
    """Lists the tasks of the program: `tasks`. `task 3` lists the calls of one of them."""
    process = debugger.GetSelectedTarget().GetProcess()
    found = tasks_of(process)
    if not found:
        print("The program has no tasks.", file=result)
    for number, thread, base, after, does in found[: values.MOST_ELEMENTS]:
        calls = calls_of(process, base, after)
        if thread:
            runs = process.GetThreadByID(thread)
            calls = (f"{frame.GetFunctionName()} at {frame.GetLineEntry().GetFileSpec().GetFilename()}:"
                     f"{frame.GetLineEntry().GetLine()}" for frame in runs if is_code(frame))
        if not argument:
            print(f"  {number or 'main':<5} {does:<32}  {next(calls, '')}", file=result)
        elif argument == str(number or "main"):
            print("\n".join(calls), file=result)
    if len(found) > values.MOST_ELEMENTS and not argument:
        print(f"  ... {len(found) - values.MOST_ELEMENTS} more", file=result)


def __lldb_init_module(debugger, _session):
    values.host = Lldb()
    for command in (
        # All tasks run on one thread, so that a step goes on with the task that it is in.
        "settings set target.env-vars TOKIO_WORKER_THREADS=1 ASTERION_SPARE_THREADS=0",
        f'settings set target.process.thread.step-avoid-regexp "^{NOT_CODE}"',
        f"type summary add -v -w asterion -F {__name__}.summary -x .",
        "type category enable asterion",
        f"command script add -f {__name__}.tasks tasks",
        f"command script add -f {__name__}.tasks task",
        f"target stop-hook add -P {__name__}.StepOn",
        "process handle SIGPROF -n false -s false -p true",
    ):
        debugger.HandleCommand(command)
    stop = debugger.GetSelectedTarget().BreakpointCreateByName(PANICKED)
    stop.SetScriptCallbackFunction(f"{__name__}.panicked")
