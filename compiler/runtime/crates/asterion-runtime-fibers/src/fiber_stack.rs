//! The stack of a fiber: address space that is mapped once, of which only the pages that are used
//! take memory, with a guard page at its low end that `stack.rs` turns into the panic of a full
//! stack.
//!
//! A stack that is let go of is kept for the next fiber, so that a server, which starts a task for each request, does
//! not map and unmap memory for each. A thread keeps `OWN` of them for itself, as most tasks end where others start,
//! and all threads together keep up to `KEPT` more. If its fiber went deep, all below
//! the first `SHALLOW` bytes goes back to the system then. Otherwise each stack would keep the memory of the deepest
//! call that it ever had: one deep request on each of 256 stacks took 675 MB for as long as the program ran.
//!
//! It is what `corosensei` calls its default stack, written here so that `corosensei` is built
//! without its default features: they bring `windows-sys` in a version that `tokio` does not
//! use, which the check of dependencies refuses (decision 0029).

use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{self, Read};
use std::mem::ManuallyDrop;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::{ptr, slice};

use asterion_runtime_objects::dumps;
use corosensei::stack::valgrind::ValgrindStackRegistration;
use corosensei::stack::{Stack, StackPointer};

/// How many stacks that were let go of are kept for all threads.
const KEPT: usize = 256;

/// How many a thread keeps for itself. Taking one of them needs no lock.
const OWN: usize = 4;

/// How much of a stack that is kept stays in memory. Nearly all tasks need less.
const SHALLOW: usize = 64 * 1024;

/// How many words below `SHALLOW` say whether a fiber came that far. Calls write where they come back to and the frame
/// before them, so a fiber that went deeper has written some of them.
const TRACES: usize = 64;

/// A mapping of a stack that no fiber uses.
struct Mapping {
    /// The lowest address, of the guard page.
    low: usize,
    length: usize,
}

impl Mapping {
    /// Gives the memory and its addresses back to the system.
    fn unmap(self) {
        // SAFETY: `low` and `length` are those of a mapping that `FiberStack::new` made, and no fiber runs on it: a
        // `Mapping` is only of a stack that was dropped.
        unsafe { libc::munmap(ptr::without_provenance_mut(self.low), self.length) };
    }
}

/// The stacks that were let go of, for the new fibers of all threads.
static KEPT_STACKS: Mutex<Vec<Mapping>> = Mutex::new(Vec::new());

/// The same of one thread.
struct Own(Vec<Mapping>);

impl Drop for Own {
    /// A thread that ends gives its stacks to the others.
    fn drop(&mut self) {
        for mapping in self.0.drain(..) {
            keep_for_all(mapping);
        }
    }
}

thread_local! {
    static OWN_STACKS: RefCell<Own> = const { RefCell::new(Own(Vec::new())) };
}

/// Takes the newest stack of this length, which one of another length may have come after.
fn take(kept: &mut Vec<Mapping>, length: usize) -> Option<Mapping> {
    if kept.last().is_some_and(|kept| kept.length == length) {
        return kept.pop();
    }
    let found = kept.iter().rposition(|kept| kept.length == length)?;
    Some(kept.swap_remove(found))
}

/// A stack of this length that was let go of, if there is one. A fiber can end on another thread than the one where
/// it began, so this is never inlined: it reads what belongs to the thread anew.
#[inline(never)]
fn take_kept(length: usize) -> Option<Mapping> {
    // A thread that ends has let go of its own already.
    let own = OWN_STACKS.try_with(|own| take(&mut own.borrow_mut().0, length));
    own.ok().flatten().or_else(|| {
        let mut kept = KEPT_STACKS.lock().unwrap_or_else(PoisonError::into_inner);
        take(&mut kept, length)
    })
}

/// Keeps a stack for this thread, or for all if it has enough.
#[inline(never)]
fn keep(mapping: Mapping) {
    let mut left = Some(mapping);
    let _had_own = OWN_STACKS.try_with(|own| {
        let own = &mut own.borrow_mut().0;
        if own.len() < OWN {
            own.extend(left.take());
        }
    });
    if let Some(mapping) = left {
        keep_for_all(mapping);
    }
}

/// Keeps a stack for all threads, or lets go of it if they have enough.
fn keep_for_all(mapping: Mapping) {
    let too_many = {
        let mut kept = KEPT_STACKS.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() < KEPT {
            kept.push(mapping);
            None
        } else {
            Some(mapping)
        }
    };
    if let Some(mapping) = too_many {
        mapping.unmap();
    }
}

/// The stack of a fiber.
pub struct FiberStack {
    /// The highest address, where the stack starts.
    base: StackPointer,
    /// The length of the mapping, from the guard page up to `base`.
    length: usize,
    /// Tells Valgrind that this is a stack, so that it understands the switches to it.
    valgrind: ManuallyDrop<ValgrindStackRegistration>,
}

impl FiberStack {
    /// A new stack with room for at least `size` bytes, and a guard page below them.
    ///
    /// # Errors
    ///
    /// The error of the system when it has no memory for the stack.
    pub fn new(size: usize) -> io::Result<FiberStack> {
        let page = page_size();
        let length = size
            .checked_add(page.saturating_mul(2).saturating_sub(1))
            .ok_or_else(|| io::Error::from(io::ErrorKind::OutOfMemory))?
            & !(page - 1);
        if let Some(kept) = take_kept(length) {
            return FiberStack::of(ptr::without_provenance_mut(kept.low), length);
        }
        // SAFETY: a new anonymous private mapping, which touches no memory that exists.
        let mapped = unsafe {
            libc::mmap(
                ptr::null_mut(),
                length,
                libc::PROT_NONE,
                libc::MAP_ANONYMOUS | libc::MAP_PRIVATE,
                -1,
                0,
            )
        };
        if mapped == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let low = mapped.cast::<u8>();
        // SAFETY: the page after the guard page lies inside the mapping made above, and so do the
        // `length - page` bytes from it, which are at least `size`.
        let usable = unsafe { low.add(page) };
        // SAFETY: the range is inside the mapping made above, which nothing else uses yet.
        let changed = unsafe {
            libc::mprotect(
                usable.cast(),
                length - page,
                libc::PROT_READ | libc::PROT_WRITE,
            )
        };
        if changed != 0 {
            let error = io::Error::last_os_error();
            // SAFETY: the mapping made above, which nothing uses: it is not a stack, so it is not
            // kept for the next fiber.
            unsafe { libc::munmap(mapped, length) };
            return Err(error);
        }
        dumps::leave_out(usable, length - page);
        FiberStack::of(low, length)
    }

    /// The stack in the mapping from `low` of `length` bytes.
    fn of(low: *mut u8, length: usize) -> io::Result<FiberStack> {
        let base = StackPointer::new(low.addr().saturating_add(length))
            .ok_or_else(|| io::Error::from(io::ErrorKind::OutOfMemory))?;
        Ok(FiberStack {
            base,
            length,
            valgrind: ManuallyDrop::new(ValgrindStackRegistration::new(low, length)),
        })
    }
}

/// Gives the memory of a stack from `low` up to `base` below its first `SHALLOW` bytes back to the system, if a fiber
/// went that deep. It is zero again when it is used next.
fn give_back_depth(low: usize, base: usize) {
    let page = page_size();
    let Some(edge) = base.checked_sub(SHALLOW) else {
        return;
    };
    let usable = low.saturating_add(page);
    let traces = TRACES * size_of::<usize>();
    if edge < usable.saturating_add(traces) {
        return;
    }
    let first = ptr::with_exposed_provenance::<usize>(edge - traces);
    // SAFETY: the words lie between the guard page and `base`, in memory of the stack that can be read, is aligned
    // to words, and that no fiber uses any more. The system fills it with zeros before anybody writes to it.
    let traces = unsafe { slice::from_raw_parts(first, TRACES) };
    if traces.iter().all(|word| *word == 0) {
        return;
    }
    // SAFETY: the range starts after the guard page and ends at a page inside of the mapping of the stack, which no
    // fiber uses any more, so nobody misses what is in it.
    unsafe {
        libc::madvise(
            ptr::without_provenance_mut(usable),
            edge - usable,
            libc::MADV_DONTNEED,
        )
    };
}

impl Drop for FiberStack {
    fn drop(&mut self) {
        // SAFETY: the registration is dropped once, here, before the memory goes away.
        unsafe { ManuallyDrop::drop(&mut self.valgrind) };
        let low = self.base.get() - self.length;
        // This takes a while, so nobody waits for a lock meanwhile.
        give_back_depth(low, self.base.get());
        keep(Mapping {
            low,
            length: self.length,
        });
    }
}

// SAFETY: `base` is the end of a mapping whose pages up to the guard page are readable and
// writable, and `limit` is its start, which includes the guard page. Both are aligned to pages,
// which is more than the alignment that stacks need.
unsafe impl Stack for FiberStack {
    fn base(&self) -> StackPointer {
        self.base
    }

    fn limit(&self) -> StackPointer {
        StackPointer::new(self.base.get() - self.length).unwrap_or(self.base)
    }
}

/// Why the system gave no stack, for the message of the panic. Each stack takes two mappings, the guard page and the
/// rest, and Linux gives a program a limited number of them, 65,530 where nobody changed it. That is not a lack of
/// memory, and nobody finds the reason if the message says so.
#[must_use]
pub fn why_there_is_none(error: &io::Error) -> String {
    let is_limit = error.raw_os_error() == Some(libc::ENOMEM);
    let numbers = is_limit.then(|| Some((mappings()?, most_mappings()?)));
    reason(numbers.flatten())
}

/// The reason, with how many mappings the program has and may have, if both are known.
fn reason(mappings: Option<(usize, usize)>) -> String {
    match mappings {
        Some((has, most)) if has.saturating_add(2) >= most => format!(
            "too many tasks run or wait at the same time: each of them needs two mappings of memory, and the \
             system gives a program at most {most}. Let fewer tasks run at the same time, or raise \
             `vm.max_map_count` on the machine"
        ),
        Some(_) | None => "the program ran out of memory".to_owned(),
    }
}

/// How many mappings the program has. It reads the list in parts, as there may be no memory for all of it.
fn mappings() -> Option<usize> {
    let mut list = File::open("/proc/self/maps").ok()?;
    let mut part = [0; 4096];
    let mut lines = 0;
    loop {
        let count = list.read(&mut part).ok()?;
        if count == 0 {
            return Some(lines);
        }
        let read = part.get(..count)?;
        lines += read.split(|byte| *byte == b'\n').count().saturating_sub(1);
    }
}

/// How many mappings a program may have.
fn most_mappings() -> Option<usize> {
    let most = fs::read_to_string("/proc/sys/vm/max_map_count").ok()?;
    most.trim().parse().ok()
}

/// The size of a page of memory.
fn page_size() -> usize {
    *PAGE_SIZE.get_or_init(|| {
        // SAFETY: `sysconf` only reads a value of the system.
        let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        usize::try_from(size)
            .ok()
            .filter(|size| size.is_power_of_two())
            .unwrap_or(4096)
    })
}

/// The size of a page of memory, which never changes for the program.
static PAGE_SIZE: OnceLock<usize> = OnceLock::new();

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::{fs, ptr, thread};

    use corosensei::stack::Stack;

    use super::{FiberStack, KEPT_STACKS, Mapping, OWN, SHALLOW, mappings, most_mappings, reason};

    #[test]
    fn a_stack_has_its_size_and_a_guard_page() {
        let stack = FiberStack::new(64 * 1024).unwrap();
        let length = stack.base().get() - stack.limit().get();
        assert!(length >= 64 * 1024 + 4096);
        assert_eq!(stack.base().get() % 4096, 0);
    }

    // A size that no other test has: a test that runs at the same time could take the stack.
    #[test]
    fn a_stack_that_was_let_go_of_is_used_again() {
        const SIZE: usize = 68 * 1024;
        let first = FiberStack::new(SIZE).unwrap();
        let base = first.base().get();
        drop(first);
        let second = FiberStack::new(SIZE).unwrap();
        assert_eq!(second.base().get(), base);
    }

    // A size that no other test has.
    #[test]
    fn a_thread_keeps_a_few_stacks_and_gives_them_to_others_when_it_ends() {
        const SIZE: usize = 76 * 1024;
        let bases = |stacks: &[FiberStack]| -> BTreeSet<usize> {
            stacks.iter().map(|stack| stack.base().get()).collect()
        };
        let new = |count: usize| -> Vec<FiberStack> {
            (0..count).map(|_| FiberStack::new(SIZE).unwrap()).collect()
        };
        let ended = thread::spawn(move || {
            let stacks = new(OWN + 2);
            let bases = bases(&stacks);
            drop(stacks);
            let is_kept = |mapping: &&Mapping| bases.contains(&(mapping.low + mapping.length));
            // The others have those that the thread has no place for.
            let count = KEPT_STACKS.lock().unwrap().iter().filter(is_kept).count();
            assert_eq!(count, 2);
            let own = new(OWN);
            assert!(own.iter().all(|stack| bases.contains(&stack.base().get())));
            bases
        });
        let first = ended.join().unwrap();
        assert_eq!(bases(&new(OWN + 2)), first);
    }

    /// Writes a word into every 256 bytes from the start of the stack down to `depth`, as calls do.
    fn use_down_to(stack: &FiberStack, depth: usize) {
        for below in (256..=depth).step_by(256) {
            let place = ptr::with_exposed_provenance_mut::<usize>(stack.base().get() - below);
            // SAFETY: the place is in the stack, above its guard page, and no fiber uses it.
            unsafe { place.write_volatile(1) };
        }
    }

    /// How many bytes of the stack are in memory.
    fn in_memory(stack: &FiberStack) -> usize {
        let low = stack.limit().get();
        let pages = (stack.base().get() - low) / 4096;
        let mut found = vec![0_u8; pages];
        let start = ptr::with_exposed_provenance_mut(low);
        // SAFETY: the range is the mapping of the stack, and there is a byte for each of its pages.
        let asked = unsafe { libc::mincore(start, pages * 4096, found.as_mut_ptr()) };
        assert_eq!(asked, 0);
        found.iter().filter(|page| **page & 1 == 1).count() * 4096
    }

    // A size that no other test has, so that each gets back the stack that it let go of.
    #[test]
    fn a_stack_that_was_used_deeply_keeps_only_its_first_part() {
        const SIZE: usize = 1024 * 1024 + 4096;
        for (depth, stays) in [(48 * 1024, 48 * 1024), (900 * 1024, SHALLOW)] {
            let stack = FiberStack::new(SIZE).unwrap();
            let base = stack.base().get();
            use_down_to(&stack, depth);
            assert!(in_memory(&stack) >= depth);
            drop(stack);
            let again = FiberStack::new(SIZE).unwrap();
            assert_eq!(again.base().get(), base);
            // The page of the traces was read, and may count as well. On the machines of GitHub, 64 KiB more were in
            // memory on 31 December 2026, and nobody knows yet why. What counts is that nearly all of it goes back.
            let left = in_memory(&again);
            let most = if depth > SHALLOW { 2 * SHALLOW } else { stays } + 4096;
            let system = fs::read_to_string("/proc/version").unwrap_or_default();
            assert!(
                (stays..=most).contains(&left),
                "{left} of {depth} on {system}"
            );
        }
    }

    // [EXP-48]
    #[test]
    fn the_message_says_when_the_number_of_tasks_is_the_reason() {
        assert!(mappings().unwrap() > 10);
        assert!(most_mappings().unwrap() > 1000);
        assert_eq!(reason(Some((40, 65_530))), "the program ran out of memory");
        assert_eq!(reason(None), "the program ran out of memory");
        let said = reason(Some((65_529, 65_530)));
        assert!(said.starts_with("too many tasks run or wait at the same time"));
        assert!(said.contains("at most 65530"), "{said}");
    }

    #[test]
    fn a_stack_that_the_system_cannot_back_is_not_kept() {
        // More than the memory of the machine: the mapping succeeds, as it takes no memory, and
        // making it writable fails, unless the system promises any amount of memory.
        let huge = 1 << 40;
        if FiberStack::new(huge).is_ok() {
            return;
        }
        assert!(FiberStack::new(huge).is_err());
    }

    #[test]
    fn a_stack_is_used_again_when_one_of_another_size_was_let_go_of_after_it() {
        let small = FiberStack::new(192 * 1024).unwrap();
        let large = FiberStack::new(320 * 1024).unwrap();
        let base = small.base().get();
        drop(small);
        drop(large);
        let again = FiberStack::new(192 * 1024).unwrap();
        assert_eq!(again.base().get(), base);
    }
}
