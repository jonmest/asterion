//! The memory of objects while Miri runs the tests: each block comes from the allocator of the standard library
//! and goes back to it, so that Miri sees a block that is used after it was freed, or by two threads at once.
//! Blocks that wait to be used again would hide that, and Miri knows no reserved region.

use std::alloc::{self, Layout};
use std::ptr;

/// The bytes before each block, which hold its size. So the block has the alignment of all others.
const BEFORE: usize = 16;

/// The layout of a block of `bytes` bytes with its size before it, if there can be one.
fn layout(bytes: usize) -> Option<Layout> {
    let whole = bytes.checked_add(BEFORE)?;
    Layout::from_size_align(whole, BEFORE).ok()
}

/// Memory for at least `bytes` bytes, aligned to 16. Null if there is none.
pub(crate) fn allocate(bytes: usize) -> *mut u8 {
    let Some(layout) = layout(bytes) else {
        return ptr::null_mut();
    };
    // SAFETY: the layout has at least `BEFORE` bytes, so it is not empty.
    let start = unsafe { alloc::alloc(layout) };
    if start.is_null() {
        return start;
    }
    // Objects are found by their address alone.
    start.expose_provenance();
    // SAFETY: the allocation begins with `BEFORE` bytes for the size.
    unsafe { start.cast::<[u8; 8]>().write(bytes.to_ne_bytes()) };
    start.wrapping_add(BEFORE)
}

/// Lets go of a block from `allocate`.
pub(crate) fn free(block: *mut u8) {
    if block.is_null() {
        return;
    }
    let start = block.wrapping_sub(BEFORE);
    // SAFETY: `allocate` put the size `BEFORE` bytes before the block, in the same allocation.
    let bytes = usize::from_ne_bytes(unsafe { start.cast::<[u8; 8]>().read() });
    if let Some(layout) = layout(bytes) {
        // SAFETY: `allocate` got `start` with this layout, and nothing uses the block any more.
        unsafe { alloc::dealloc(start, layout) };
    }
}
