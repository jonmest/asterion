//! The stack of a fiber: address space that is mapped once, of which only the pages that are used
//! take memory, with a guard page at its low end that `stack.rs` turns into the panic of a full
//! stack.
//!
//! A stack that is let go of is kept for the next fiber, up to `KEPT` of them, so that a server,
//! which starts a task for each request, does not map and unmap memory for each.
//!
//! It is what `corosensei` calls its default stack, written here so that `corosensei` is built
//! without its default features: they bring `windows-sys` in a version that `tokio` does not
//! use, which the check of dependencies refuses (decision 0029).

use std::io;
use std::mem::ManuallyDrop;
use std::ptr;
use std::sync::{Mutex, PoisonError};

use asterion_runtime_objects::dumps;
use corosensei::stack::valgrind::ValgrindStackRegistration;
use corosensei::stack::{Stack, StackPointer};

/// How many stacks that were let go of are kept.
const KEPT: usize = 256;

/// A mapping of a stack that no fiber uses.
struct Mapping {
    /// The lowest address, of the guard page.
    low: usize,
    length: usize,
}

/// The stacks that were let go of, for new fibers.
static KEPT_STACKS: Mutex<Vec<Mapping>> = Mutex::new(Vec::new());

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
        let kept = {
            let mut kept = KEPT_STACKS.lock().unwrap_or_else(PoisonError::into_inner);
            // The newest one of the length, which a stack of another length may have come after.
            let found = kept.iter().rposition(|kept| kept.length == length);
            found.map(|position| kept.swap_remove(position))
        };
        if let Some(kept) = kept {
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

impl Drop for FiberStack {
    fn drop(&mut self) {
        // SAFETY: the registration is dropped once, here, before the memory goes away.
        unsafe { ManuallyDrop::drop(&mut self.valgrind) };
        let low = self.base.get() - self.length;
        let mut kept = KEPT_STACKS.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() < KEPT {
            kept.push(Mapping {
                low,
                length: self.length,
            });
            return;
        }
        drop(kept);
        // SAFETY: `low` and `length` are those of the mapping that `new` made, and no fiber runs
        // on the stack any more when it is dropped.
        unsafe { libc::munmap(ptr::without_provenance_mut(low), self.length) };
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

/// The size of a page of memory.
fn page_size() -> usize {
    // SAFETY: `sysconf` only reads a value of the system.
    let size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    usize::try_from(size)
        .ok()
        .filter(|size| size.is_power_of_two())
        .unwrap_or(4096)
}

#[cfg(test)]
mod tests {
    use corosensei::stack::Stack;

    use super::FiberStack;

    #[test]
    fn a_stack_has_its_size_and_a_guard_page() {
        let stack = FiberStack::new(64 * 1024).unwrap();
        let length = stack.base().get() - stack.limit().get();
        assert!(length >= 64 * 1024 + 4096);
        assert_eq!(stack.base().get() % 4096, 0);
    }

    #[test]
    fn a_stack_that_was_let_go_of_is_used_again() {
        let first = FiberStack::new(64 * 1024).unwrap();
        let base = first.base().get();
        drop(first);
        let second = FiberStack::new(64 * 1024).unwrap();
        assert_eq!(second.base().get(), base);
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
