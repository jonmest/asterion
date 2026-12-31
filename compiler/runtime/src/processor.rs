//! The entry of a program for x86-64, which asks whether this processor can run it (decision 0122).
//!
//! Compiled code uses instructions that such processors have since 2013 or 2015, and so do the functions that copy
//! memory (decision 0133). On an older one, the first of them would end the program with a signal that says nothing. musl
//! copies memory before `main`, so `main` would be too late to ask. This is the first code that runs, and it goes on to
//! the start of musl if everything is there.
//!
//! It is in assembly because it runs before anything is ready. musl has not put the addresses in tables right yet, and
//! Rust may call a function through such a table, or copy with one that needs what is asked for here. So all of it,
//! with its texts, is one piece whose parts find each other by their distance.

use std::arch::global_asm;

// `build.rs` names `asterion_entry` as the entry. The system gives the number of the arguments, the arguments, and the
// environment on the stack, and something for the C library in `rdx`. musl gets both as they were. The other functions
// are called as those of C are, so that tests can do it. A set of needs has a bit for each name, in their order.
global_asm!(
    ".pushsection .text.asterion_entry,\"ax\",@progbits",
    ".globl asterion_entry, asterion_entry_missing, asterion_entry_without, asterion_entry_say, asterion_entry_names",
    ".hidden asterion_entry, asterion_entry_missing, asterion_entry_without, asterion_entry_say, asterion_entry_names",
    ".type asterion_entry,@function",
    "asterion_entry:",
    ".cfi_startproc",
    ".cfi_undefined rip",
    "mov r12, rsp",
    "mov r13, rdx",
    "and rsp, -16",
    "sub rsp, {room}",
    "call asterion_entry_missing",
    "mov r14d, eax",
    "mov rdi, r12",
    "call asterion_entry_without",
    "or eax, r14d",
    "jnz 2f",
    "mov rsp, r12",
    "mov rdx, r13",
    "jmp _start",
    // The sentence goes to the standard error, and the program ends as others do that cannot begin.
    "2:",
    "mov edi, eax",
    "mov rsi, rsp",
    "call asterion_entry_say",
    "mov rdx, rax",
    "mov rsi, rsp",
    "mov edi, 2",
    "mov eax, {write}",
    "syscall",
    "mov edi, 70",
    "mov eax, {exit}",
    "syscall",
    "ud2",
    ".cfi_endproc",
    ".size asterion_entry, . - asterion_entry",
    // The set of what this processor does not have. `r8d`, `r9d`, and `r10d` hold what it says about itself.
    ".type asterion_entry_missing,@function",
    "asterion_entry_missing:",
    "push rbx",
    "xor eax, eax",
    "xor ecx, ecx",
    "cpuid",
    "mov r11d, eax",
    "mov eax, 1",
    "xor ecx, ecx",
    "cpuid",
    "mov r8d, ecx",
    "xor r9d, r9d",
    "cmp r11d, 7",
    "jb 2f",
    "mov eax, 7",
    "xor ecx, ecx",
    "cpuid",
    "mov r9d, ebx",
    "2:",
    "xor r10d, r10d",
    "mov eax, 0x80000000",
    "cpuid",
    "cmp eax, 0x80000001",
    "jb 3f",
    "mov eax, 0x80000001",
    "cpuid",
    "mov r10d, ecx",
    // AVX, FMA, and AVX2 count only if the system keeps their registers when another thread runs. Bit 27 says whether
    // it can be asked.
    "3:",
    "bt r8d, 27",
    "jnc 4f",
    "xor ecx, ecx",
    "xgetbv",
    "and eax, 6",
    "cmp eax, 6",
    "je 5f",
    "4:",
    "btr r8d, 28",
    "btr r8d, 12",
    "btr r9d, 5",
    "5:",
    "xor eax, eax",
    ".macro asterion_need word, bit, number",
    "bt \\word, \\bit",
    "jc 6f",
    "bts eax, \\number",
    "6:",
    ".endm",
    "asterion_need r8d, 0, 0",
    "asterion_need r8d, 9, 1",
    "asterion_need r8d, 19, 2",
    "asterion_need r8d, 20, 3",
    "asterion_need r8d, 23, 4",
    "asterion_need r8d, 13, 5",
    "asterion_need r8d, 28, 6",
    "asterion_need r9d, 5, 7",
    "asterion_need r9d, 3, 8",
    "asterion_need r9d, 8, 9",
    "asterion_need r8d, 12, 10",
    "asterion_need r10d, 5, 11",
    ".purgem asterion_need",
    "pop rbx",
    "ret",
    ".size asterion_entry_missing, . - asterion_entry_missing",
    // The set of what `ASTERION_WITHOUT` names, for the stack of the start in `rdi`. The environment comes after the
    // number of the arguments, the arguments, and a zero.
    ".type asterion_entry_without,@function",
    "asterion_entry_without:",
    "mov rax, [rdi]",
    "lea rdi, [rdi + rax * 8 + 16]",
    "2:",
    "mov rsi, [rdi]",
    "add rdi, 8",
    "test rsi, rsi",
    "jz 8f",
    "lea rdx, [rip + 20f]",
    "3:",
    "mov al, [rdx]",
    "test al, al",
    "jz 4f",
    "cmp al, [rsi]",
    "jne 2b",
    "inc rdx",
    "inc rsi",
    "jmp 3b",
    // `rsi` is at what the variable is set to, and each name is compared with it.
    "4:",
    "lea rdx, [rip + asterion_entry_names]",
    "xor ecx, ecx",
    "5:",
    "cmp ecx, {count}",
    "je 8f",
    "mov r8, rsi",
    "6:",
    "mov al, [rdx]",
    "cmp al, [r8]",
    "jne 7f",
    "test al, al",
    "jz 9f",
    "inc rdx",
    "inc r8",
    "jmp 6b",
    "7:",
    "mov al, [rdx]",
    "inc rdx",
    "test al, al",
    "jnz 7b",
    "inc ecx",
    "jmp 5b",
    "8:",
    "xor eax, eax",
    "ret",
    "9:",
    "mov eax, 1",
    "shl eax, cl",
    "ret",
    ".size asterion_entry_without, . - asterion_entry_without",
    // Writes the sentence about the set in `edi` to the place in `rsi`, and gives its length.
    ".type asterion_entry_say,@function",
    "asterion_entry_say:",
    "mov r8, rsi",
    "lea rdx, [rip + 21f]",
    "2:",
    "mov al, [rdx]",
    "inc rdx",
    "test al, al",
    "jz 3f",
    "mov [rsi], al",
    "inc rsi",
    "jmp 2b",
    "3:",
    "lea rdx, [rip + asterion_entry_names]",
    "xor ecx, ecx",
    "xor r9d, r9d",
    "4:",
    "bt edi, ecx",
    "jnc 6f",
    "test r9d, r9d",
    "jz 5f",
    "mov word ptr [rsi], 0x202c",
    "add rsi, 2",
    "5:",
    "mov r9d, 1",
    "mov al, [rdx]",
    "inc rdx",
    "test al, al",
    "jz 7f",
    "mov [rsi], al",
    "inc rsi",
    "jmp 5b",
    "6:",
    "mov al, [rdx]",
    "inc rdx",
    "test al, al",
    "jnz 6b",
    "7:",
    "inc ecx",
    "cmp ecx, {count}",
    "jne 4b",
    "mov byte ptr [rsi], 10",
    "inc rsi",
    "mov rax, rsi",
    "sub rax, r8",
    "ret",
    ".size asterion_entry_say, . - asterion_entry_say",
    // The names of `X64_NEEDS` in the same order, each with a zero after it.
    "asterion_entry_names:",
    ".asciz \"sse3\"",
    ".asciz \"ssse3\"",
    ".asciz \"sse4.1\"",
    ".asciz \"sse4.2\"",
    ".asciz \"popcnt\"",
    ".asciz \"cmpxchg16b\"",
    ".asciz \"avx\"",
    ".asciz \"avx2\"",
    ".asciz \"bmi1\"",
    ".asciz \"bmi2\"",
    ".asciz \"fma\"",
    ".asciz \"lzcnt\"",
    // A test says so what this processor shall not have.
    "20:",
    ".asciz \"ASTERION_WITHOUT=\"",
    "21:",
    ".ascii \"error: this program needs a newer processor: of the level x86-64-v3, as Intel makes them \"",
    ".asciz \"since 2013 and AMD since 2015. This one does not have \"",
    ".popsection",
    room = const ROOM,
    count = const asterion_abi::X64_NEEDS.len(),
    write = const libc::SYS_write,
    exit = const libc::SYS_exit_group,
);

/// The bytes for the sentence on the stack: more than it has with all names, and a multiple of 16.
const ROOM: usize = 400;

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};

    use asterion_abi::X64_NEEDS;

    use super::ROOM;

    unsafe extern "C" {
        fn asterion_entry_missing() -> u32;
        fn asterion_entry_without(stack: *const usize) -> u32;
        fn asterion_entry_say(missing: u32, line: *mut u8) -> usize;
        static asterion_entry_names: u8;
    }

    #[test]
    fn the_names_are_those_of_the_list() {
        let mut name = &raw const asterion_entry_names;
        for wanted in X64_NEEDS {
            // SAFETY: the names follow each other, each with a zero at its end, and there are as many as in the list.
            let found = unsafe { CStr::from_ptr(name.cast()) };
            assert_eq!(found.to_str(), Ok(wanted));
            name = name.wrapping_add(wanted.len() + 1);
        }
    }

    #[test]
    fn the_processor_lacks_what_rust_does_not_find() {
        let found = [
            is_x86_feature_detected!("sse3"),
            is_x86_feature_detected!("ssse3"),
            is_x86_feature_detected!("sse4.1"),
            is_x86_feature_detected!("sse4.2"),
            is_x86_feature_detected!("popcnt"),
            is_x86_feature_detected!("cmpxchg16b"),
            is_x86_feature_detected!("avx"),
            is_x86_feature_detected!("avx2"),
            is_x86_feature_detected!("bmi1"),
            is_x86_feature_detected!("bmi2"),
            is_x86_feature_detected!("fma"),
            is_x86_feature_detected!("lzcnt"),
        ];
        // SAFETY: this only asks the processor.
        let missing = unsafe { asterion_entry_missing() };
        assert_eq!(found.len(), X64_NEEDS.len());
        for (number, found) in found.into_iter().enumerate() {
            assert_eq!(missing >> number & 1 == 0, found, "{}", X64_NEEDS[number]);
        }
    }

    /// What `ASTERION_WITHOUT` takes away in an environment.
    fn without(environment: &[&str]) -> u32 {
        let argument = CString::new("ASTERION_WITHOUT=sse3").unwrap();
        let texts = environment.iter().map(|text| CString::new(*text).unwrap());
        let texts: Vec<CString> = texts.collect();
        let mut stack = vec![1, argument.as_ptr().expose_provenance(), 0];
        stack.extend(texts.iter().map(|text| text.as_ptr().expose_provenance()));
        stack.push(0);
        // SAFETY: the words are what the system puts on the stack, and the texts are there until the end.
        unsafe { asterion_entry_without(stack.as_ptr()) }
    }

    #[test]
    fn a_variable_takes_one_thing_away() {
        for (number, name) in X64_NEEDS.into_iter().enumerate() {
            let variable = format!("ASTERION_WITHOUT={name}");
            assert_eq!(without(&["A=1", &variable, "B="]), 1 << number, "{name}");
        }
        for other in ["avx512f", "av", "avx22", "", "sse3 "] {
            let variable = format!("ASTERION_WITHOUT={other}");
            assert_eq!(without(&[&variable]), 0, "{other}");
        }
        assert_eq!(without(&[]), 0);
        assert_eq!(without(&["ASTERION_WITH=avx", "XASTERION_WITHOUT=avx"]), 0);
    }

    #[test]
    fn the_sentence_names_everything_that_is_missing() {
        for missing in 1..1_u32 << X64_NEEDS.len() {
            let mut line = [b'!'; ROOM];
            // SAFETY: the sentence with all names fits, which the next lines show for each set.
            let length = unsafe { asterion_entry_say(missing, line.as_mut_ptr()) };
            let names = X64_NEEDS.into_iter().enumerate();
            let names = names.filter(|(number, _)| missing >> number & 1 == 1);
            let names: Vec<&str> = names.map(|(_, name)| name).collect();
            let wanted = format!(
                "error: this program needs a newer processor: of the level x86-64-v3, as Intel makes them since 2013 \
                 and AMD since 2015. This one does not have {}\n",
                names.join(", ")
            );
            assert_eq!(str::from_utf8(&line[..length]), Ok(wanted.as_str()));
            assert!(line[length..].iter().all(|byte| *byte == b'!'));
        }
    }
}
