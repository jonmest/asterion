"""Shows a program written in Asterion in gdb (PRG-76). `asterion debug` loads it."""

import os
import struct
import sys

import gdb
import gdb.unwinder

sys.path.insert(0, os.path.dirname(__file__))
import asterion_values as values


# The file that the code of the libraries is in (`asterion-codegen-native/src/debug/lines.rs`).
LIBRARIES = "the libraries"
# The types whose values gdb does not show by itself as Asterion writes them.
SHOWN = (gdb.TYPE_CODE_TYPEDEF, gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_CHAR, gdb.TYPE_CODE_FLT)
# No frame is larger than the largest stack, that of `main`.
STACK = 1 << 30


class Gdb:
    """What the first part needs of gdb."""

    def read(self, address, size):
        if not size:
            return b""
        try:
            return gdb.selected_inferior().read_memory(address, size).tobytes()
        except (gdb.MemoryError, OverflowError):
            raise values.Missing() from None

    def kind(self, ty):
        if ty.code == gdb.TYPE_CODE_TYPEDEF:
            to = ty.target()
            if to.code == gdb.TYPE_CODE_PTR:
                return self.object_kind(ty.name, to.target())
            return values.Kind(ty.name, "wrapper", inner=to)
        if ty.code == gdb.TYPE_CODE_PTR:
            # The result of a function has lost its name on the way through gdb.
            return self.object_kind(ty.target().name, ty.target())
        if ty.code == gdb.TYPE_CODE_STRUCT:
            return values.structure_kind(ty.name, ty.fields())
        return values.number_kind(ty.name, ty.sizeof)

    def object_kind(self, name, of):
        def fields(ty=of):
            return [(field.name, field.type, field.bitpos // 8) for field in ty.fields()]

        return values.object_kind(name, of.code == gdb.TYPE_CODE_UNION, fields, lambda ty: ty.target())

    def function(self, address):
        block = gdb.block_for_pc(address)
        while block and not block.function:
            block = block.superblock
        if not block:
            return None, None
        function = block.function
        return function.name, f"{function.symtab.filename}:{function.line}" if function.symtab else None


def word_of(value):
    if value.address is not None:
        return values.word_at(int(value.address))
    if value.type.strip_typedefs().code == gdb.TYPE_CODE_FLT:
        return int.from_bytes(struct.pack("<d", float(value)), "little")
    return int(value["word"] if value.type.code == gdb.TYPE_CODE_STRUCT else value)


class Printer:
    """The text of a value in gdb."""

    def __init__(self, value):
        self.type, self.word = value.type, word_of(value)

    def to_string(self):
        # gdb 13 and later say that this is an argument in a list of calls.
        options = gdb.print_options() if hasattr(gdb, "print_options") else {}
        show = values.show_in_call if options.get("summary") else values.show
        return show(self.type, self.word)


class OpenPrinter(Printer):
    """The same for an editor, in which a person can open the value."""

    def children(self):
        for name, ty, word in values.parts(self.type, self.word):
            yield name, gdb.Value(word.to_bytes(8, "little")[: ty.sizeof], ty)


def find_printer(value):
    ty = value.type
    if ty.code == gdb.TYPE_CODE_PTR:
        is_ours = ty.target().code in (gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_UNION)
    else:
        is_ours = ty.name and ty.code in SHOWN
    if not is_ours or value.is_optimized_out:
        return None
    is_open = is_for_editor and values.parts(ty, word_of(value))
    return OpenPrinter(value) if is_open else Printer(value)


def forget_frames():
    """After the calls of a task took the place of those of the thread, or the other way round."""
    gdb.invalidate_cached_frames()
    if is_for_editor:
        # The part of gdb for editors keeps its own list.
        from gdb.dap import frames
        getattr(frames, "_clear_frame_ids", lambda _: None)(None)


def is_code(frame):
    """Whether a frame is code of the program, and not of the libraries under it."""
    symtab = frame.find_sal().symtab
    return symtab is not None and symtab.filename != LIBRARIES


def code_frame(frame):
    """The first frame from this one on that is code of the program."""
    while frame and not is_code(frame):
        frame = frame.older()
    return frame


class CodeOnly:
    """Leaves out the frames of the libraries in a list of calls. `bt -no-filters` shows them."""

    name, priority, enabled = "asterion", 100, True

    def filter(self, frames):
        frames = list(frames)
        if callers.number is not None:
            frames = frames[1:]
        return iter([frame for frame in frames if is_code(frame.inferior_frame())] or frames)


class Callers:
    """Finds the caller of a frame where gdb cannot: gdb thinks that a list of calls only goes up in
    one stack, and here it goes on in another one.

    The calls of a task go on with those of the code that opened its scope. And the calls of a task
    that a person chose (`task 3`) are shown in place of those of the thread: they are the callers of
    its newest frame. The registers of the thread stay as they are, so the program can always go on."""

    name, enabled = "asterion", True

    def __init__(self):
        self.leave()

    def leave(self):
        self.number = self.thread = None
        self.crossings = []

    def choose(self, number, call):
        self.leave()
        self.number, self.call, self.thread = number, call, gdb.selected_thread().ptid
        forget_frames()

    def __call__(self, pending):
        thread, level = gdb.selected_thread(), pending.level()
        pc, stack = int(pending.read_register("pc")), int(pending.read_register("sp"))
        if level == 0:
            self.crossings = []
            if self.number is not None and thread and thread.ptid == self.thread:
                # The place of the frame is below every other one, as that of the newest has to be.
                return self.caller(pending, FrameId(1, pc), *self.call, self.call[0])
            return None
        base = int(pending.read_register(self.registers()[0]))
        self.crossings = [crossing for crossing in self.crossings if crossing < level]
        if not 0 <= base - stack < STACK and base:
            self.crossings.append(level)
        if not self.crossings:
            return None
        try:
            outer, after = values.word_at(base), values.word_at(base + 8)
        except values.Missing:
            return None
        # Each stack is as if it was above all those before it.
        place = base + 16 + (len(self.crossings) << 48)
        return self.caller(pending, FrameId(place, pc), outer, after, base + 16)

    def caller(self, pending, frame, base, after, stack):
        info = pending.create_unwind_info(frame)
        word = gdb.lookup_type("unsigned long")
        for register, value in zip(self.registers(), (base, after, stack)):
            info.add_saved_register(register, gdb.Value(value).cast(word))
        return info

    def registers(self):
        return ("x29", "pc", "sp") if self.is_arm() else ("rbp", "rip", "rsp")

    def is_arm(self):
        return "aarch64" in gdb.selected_inferior().architecture().name()


class FrameId:
    def __init__(self, sp, pc):
        self.sp, self.pc = sp, pc


class Tasks:
    """What the runtime library says about the tasks. It runs a function of the program for it, while
    the other threads stand still."""

    def __init__(self):
        function = gdb.lookup_global_symbol("the library's list of tasks")
        if function is None or not gdb.selected_thread():
            raise gdb.GdbError("The program does not run.")
        locking = gdb.parameter("scheduler-locking")
        around, level = gdb.selected_thread(), gdb.selected_frame().level()
        # The first thread only waits for the others. On one of them, the function would change what
        # that thread noted about its last call.
        min(gdb.selected_inferior().threads(), key=lambda thread: thread.num).switch()
        gdb.execute("set scheduler-locking on")
        try:
            text = int(gdb.parse_and_eval(f"((unsigned long (*)()) {int(function.value().address)})()"))
        finally:
            gdb.execute(f"set scheduler-locking {locking}")
            around.switch()
            # Another thread and back is the newest frame again.
            gdb.execute(f"frame level {level}", to_string=True)
        lines = values.host.read(text + values.TEXT_BYTES, values.word_at(text + values.LENGTH)).decode().splitlines()
        self.all = [Task(*line.split("\t")) for line in lines]


class Task:
    def __init__(self, number, thread, base, after, does):
        self.number, self.thread, self.does = int(number), int(thread), does
        self.call = int(base), int(after)

    def show(self):
        """Makes the calls of the task those that gdb shows, and gives back the first one."""
        callers.leave()
        if self.thread:
            threads = gdb.selected_inferior().threads()
            next(thread for thread in threads if thread.ptid[1] == self.thread).switch()
            forget_frames()
            frame = code_frame(gdb.newest_frame())
            if frame:
                frame.select()
                return frame
            # It is in a library whose calls gdb cannot follow, such as that of C.
            if not 0 < self.call[0] - int(gdb.newest_frame().read_register("sp")) < STACK:
                return None
        elif not self.call[0]:
            return None
        callers.choose(self.number, self.call)
        frame = code_frame(gdb.newest_frame().older())
        if frame:
            frame.select()
        return frame


class TasksCommand(gdb.Command):
    """Lists the tasks of the program: `tasks`. `task 3` goes to one of them."""

    def invoke(self, _argument, _is_typed):
        all = Tasks().all
        thread, level = gdb.selected_thread(), gdb.selected_frame().level()
        chosen = (callers.number, callers.call) if callers.number is not None else None
        if not all:
            print("The program has no tasks.")
        for task in all[:values.MOST_ELEMENTS]:
            found = task.show()
            place = found.find_sal() if found else None
            at = f"  {found.name()} at {place.symtab.filename}:{place.line}" if found else ""
            print(f"  {task.number or 'main':<5} {task.does:<32}{at}")
        if len(all) > values.MOST_ELEMENTS:
            print(f"  ... {len(all) - values.MOST_ELEMENTS} more")
        callers.leave()
        thread.switch()
        forget_frames()
        if chosen:
            callers.choose(*chosen)
        gdb.execute(f"frame level {level}", to_string=True)


class TaskCommand(gdb.Command):
    """Goes to a task: `task 3`. The calls and variables that are shown then are those of the task,
    until the program goes on. `task main` goes to `main`."""

    def invoke(self, argument, _is_typed):
        number = 0 if argument == "main" else int(argument) if argument.isdigit() else None
        found = [task for task in Tasks().all if task.number == number]
        if not found:
            raise gdb.GdbError("`task` needs the number of a task, which `tasks` lists.")
        if not found[0].show():
            raise gdb.GdbError(f"Task {number} has not started.")
        gdb.execute("frame")


def before_step(goes_inside):
    """Before a step: stops where the program can be after it and gdb does not look.

    `step` goes into the functions that the program gives to a library, such as that of `map`, which
    gdb would pass over with the library. And after the end of a scope, the program goes on in the
    code that opened it, on another thread."""
    callers.leave()
    gdb.invalidate_cached_frames()
    try:
        frame = code_frame(gdb.newest_frame())
    except gdb.error:
        # The program does not run, which gdb says itself.
        return
    if not frame:
        return
    if goes_inside:
        names = {symbol.name for symbol in frame.find_sal().symtab.global_block()
                 if symbol.type.code == gdb.TYPE_CODE_FUNC
                 and symbol.name.startswith(("a function in ", "a handler in "))}
        for name in names:
            stops.append(StopInside(frame, function=name))
    while frame and not (callers.crossings and is_code(frame) and frame.level() >= callers.crossings[0]):
        frame = frame.older()
    if frame:
        stops.append(StopOutside(frame, f"*{frame.pc()}"))


class StopForStep(gdb.Breakpoint):
    """A stop for one step, if a frame has its place on the stack."""

    def __init__(self, frame, *place, **function):
        super().__init__(*place, internal=True, **function)
        self.silent, self.is_hit = True, False
        self.start = frame.read_register("sp")

    def is_at(self, frame):
        return is_code(frame) and frame.read_register("sp") == self.start


class StopInside(StopForStep):
    """A stop in a function that the code which takes the step called."""

    def stop(self):
        frame = gdb.newest_frame().older()
        while frame and not self.is_at(frame):
            frame = frame.older()
        self.is_hit = frame is not None
        return self.is_hit


class StopOutside(StopForStep):
    """A stop in the code that opened a scope, once that ended."""

    def stop(self):
        self.is_hit = self.is_at(gdb.newest_frame())
        return self.is_hit


def frame_of_other_thread():
    """Goes to the first thread that has code of the program, and gives back its frame."""
    around = gdb.selected_thread()
    for thread in sorted(gdb.selected_inferior().threads(), key=lambda thread: thread.num):
        thread.switch()
        frame = code_frame(gdb.newest_frame())
        if frame:
            return frame
    around.switch()
    return None


def frame_of_waiting_task():
    """Goes to the first task that waits, which is `main` unless that has not started, and gives back
    its frame."""
    for task in Tasks().all:
        frame = task.show()
        if frame:
            name = f"task {task.number}" if task.number else "main"
            print(f"The program is in a library. This is where `{name}` {task.does}:")
            return frame
    return None


def stopped(event):
    """After the program stopped, the code of the program is shown, also if it is in a library."""
    callers.leave()
    hit = event.breakpoints if isinstance(event, gdb.BreakpointEvent) else []
    is_silent = panicked in hit or any(stop.is_hit for stop in stops)
    while stops:
        stops.pop().delete()
    if panicked in hit:
        arm = callers.is_arm()
        address, size = (int(gdb.newest_frame().read_register(name)) for name in (("x0", "x1") if arm else ("rdi", "rsi")))
        print(f"The program panicked: {values.host.read(address, size).decode()}")
    frame = code_frame(gdb.newest_frame())
    if not frame and isinstance(event, gdb.SignalEvent):
        # Ctrl-C stops the thread that waits for the others, and they may all have nothing to do.
        frame = frame_of_other_thread() or frame_of_waiting_task()
        is_silent = frame is not None
    if frame:
        frame.select()
    elif isinstance(event, gdb.SignalEvent):
        print("No code of the program runs on this thread. `tasks` lists what the program does.")
    if is_silent:
        gdb.execute("frame")


def for_editor():
    """Lets a person open the values, which an editor shows as a tree."""
    global is_for_editor
    is_for_editor = True
    if int(gdb.VERSION.split(".")[0]) > 15:
        return
    # These versions run the program before the editor said where to stop in it.
    from gdb.dap.server import _commands as answers
    launch, waiting = answers["launch"], []
    answers["launch"] = lambda **arguments: waiting.append(arguments)
    answers["configurationDone"] = lambda **_: launch(**waiting.pop()) if waiting else None


# All tasks run on one thread, so that a step goes on with the task that it is in.
for setting in (
    "confirm off",
    "print thread-events off",
    "environment TOKIO_WORKER_THREADS 1",
    "environment ASTERION_SPARE_THREADS 0",
):
    gdb.execute(f"set {setting}")
gdb.execute(f"skip file {LIBRARIES}", to_string=True)
# There is a file with this name, so that gdb does not miss one.
gdb.execute(f"directory {os.path.dirname(__file__)}", to_string=True)
# What the runtime library sends itself.
gdb.execute("handle SIGPROF nostop noprint pass", to_string=True)
values.host = Gdb()
is_for_editor = False
gdb.pretty_printers.append(find_printer)
gdb.frame_filters["asterion"] = CodeOnly()
callers = Callers()
gdb.unwinder.register_unwinder(None, callers)
TasksCommand("tasks", gdb.COMMAND_STACK)
TaskCommand("task", gdb.COMMAND_STACK)
stops = []
for command in "step", "next", "finish":
    gdb.execute(f"define hook-{command}\npython before_step({command == 'step'})\nend")
panicked = gdb.Breakpoint(function="the library's stop after a panic", internal=True)
panicked.silent = True
gdb.events.stop.connect(stopped)
