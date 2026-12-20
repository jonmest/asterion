//! The stack of a fiber: address space that is mapped once, of which only the pages that are used
//! take memory, with a guard page at its low end that `stack.rs` turns into the panic of a full
//! stack.
//!
//! It is what `corosensei` calls its default stack, written here so that `corosensei` is built
//! without its default features: they bring `windows-sys` in a version that `tokio` does not
//! use, which the check of dependencies refuses (decision 0029).

use std::io;
use std::mem::ManuallyDrop;
use std::ptr;

use corosensei::stack::valgrind::ValgrindStackRegistration;
use corosensei::stack::{Stack, StackPointer};

/// The stack of a fiber.
pub(crate) struct FiberStack {
    /// The highest address, where the stack starts.
    base: StackPointer,
    /// The length of the mapping, from the guard page up to `base`.
    length: usize,
    /// Tells Valgrind that this is a stack, so that it understands the switches to it.
    valgrind: ManuallyDrop<ValgrindStackRegistration>,
}

impl FiberStack {
    /// A new stack with room for at least `size` bytes, and a guard page below them.
    pub(crate) fn new(size: usize) -> io::Result<FiberStack> {
        let page = page_size();
        let length = size
            .checked_add(page.saturating_mul(2).saturating_sub(1))
            .ok_or_else(|| io::Error::from(io::ErrorKind::OutOfMemory))?
            & !(page - 1);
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
        let base = StackPointer::new(low.addr().saturating_add(length))
            .ok_or_else(|| io::Error::from(io::ErrorKind::OutOfMemory))?;
        let stack = FiberStack {
            base,
            length,
            valgrind: ManuallyDrop::new(ValgrindStackRegistration::new(low, length)),
        };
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
            return Err(io::Error::last_os_error());
        }
        Ok(stack)
    }
}

impl Drop for FiberStack {
    fn drop(&mut self) {
        // SAFETY: the registration is dropped once, here, before the memory goes away.
        unsafe { ManuallyDrop::drop(&mut self.valgrind) };
        let low = self.base.get() - self.length;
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
    use super::FiberStack;
    use corosensei::stack::Stack;

    #[test]
    fn a_stack_has_its_size_and_a_guard_page() {
        let stack = FiberStack::new(64 * 1024).unwrap();
        let length = stack.base().get() - stack.limit().get();
        assert!(length >= 64 * 1024 + 4096);
        assert_eq!(stack.base().get() % 4096, 0);
    }
}
