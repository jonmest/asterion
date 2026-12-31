//! Counts the instructions of a call: the processor stops after each one (the trap flag of x86-64), and a signal
//! handler counts. So a count is the same on every machine and however busy it is.

/// The instructions that a function of the table runs, from its entry to its return.
#[cfg(target_arch = "x86_64")]
pub(super) use self::x64::of_call;

/// Nobody counts on other processors.
#[cfg(not(target_arch = "x86_64"))]
pub(super) fn of_call(_: u64, _: [u64; 6]) -> u64 {
    0
}

#[cfg(target_arch = "x86_64")]
mod x64 {
    use std::arch::naked_asm;
    use std::cell::Cell;
    use std::ptr::{self, NonNull};
    use std::sync::Once;
    use std::{hint, mem};

    use asterion_runtime_objects::memory;

    thread_local! {
        /// How often the processor stopped for this thread.
        static STOPS: Cell<u64> = const { Cell::new(0) };
    }

    extern "C" fn stopped(_: libc::c_int) {
        STOPS.set(STOPS.get() + 1);
    }

    fn listen() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            let handler: extern "C" fn(libc::c_int) = stopped;
            // SAFETY: an all-zero `sigaction` is a valid value; the fields that matter are set below.
            let mut action: libc::sigaction = unsafe { mem::zeroed() };
            // SAFETY: a function pointer is never null and has the size of a `NonNull`.
            let place =
                unsafe { mem::transmute::<extern "C" fn(libc::c_int), NonNull<()>>(handler) };
            action.sa_sigaction = place.addr().get();
            // SAFETY: the action is valid, and its handler only adds to a number of its thread.
            unsafe { libc::sigaction(libc::SIGTRAP, &raw const action, ptr::null_mut()) };
        });
    }

    /// Calls `code` with six words, and lets the processor stop after each instruction meanwhile.
    #[unsafe(naked)]
    extern "C" fn stepped(code: u64, arguments: *const u64) {
        naked_asm!(
            "push rbp",
            "mov rbp, rsp",
            "mov rax, rdi",
            "mov r10, rsi",
            "mov rdi, qword ptr [r10]",
            "mov rsi, qword ptr [r10 + 8]",
            "mov rdx, qword ptr [r10 + 16]",
            "mov rcx, qword ptr [r10 + 24]",
            "mov r8, qword ptr [r10 + 32]",
            "mov r9, qword ptr [r10 + 40]",
            "pushfq",
            "or qword ptr [rsp], 0x100",
            "popfq",
            "call rax",
            "pushfq",
            "and qword ptr [rsp], -0x101",
            "popfq",
            "pop rbp",
            "ret",
        )
    }

    /// A function of one instruction.
    #[unsafe(naked)]
    extern "C" fn nothing() {
        naked_asm!("ret")
    }

    fn place_of(function: extern "C" fn()) -> u64 {
        // SAFETY: a function pointer is never null and has the size of a `NonNull`.
        let place = unsafe { mem::transmute::<extern "C" fn(), NonNull<()>>(function) };
        memory::address(place.as_ptr())
    }

    fn stops(code: u64, arguments: &[u64; 6]) -> u64 {
        let before = STOPS.get();
        stepped(code, hint::black_box(arguments).as_ptr());
        STOPS.get() - before
    }

    pub(in crate::border) fn of_call(code: u64, arguments: [u64; 6]) -> u64 {
        listen();
        let around = stops(place_of(nothing), &[0; 6]) - 1;
        stops(code, &arguments) - around
    }

    // [GRD-15]
    #[test]
    fn each_instruction_counts_once() {
        #[unsafe(naked)]
        extern "C" fn three() {
            naked_asm!("nop", "nop", "ret")
        }
        assert_eq!(of_call(place_of(three), [0; 6]), 3);
    }
}
