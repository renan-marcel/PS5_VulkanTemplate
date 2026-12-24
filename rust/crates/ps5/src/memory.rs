// SPDX-License-Identifier: GPL-3.0-or-later
//! The title's allocator, the same one that the driver uses.
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{c_int, c_void};

unsafe extern "C" {
    fn posix_memalign(out: *mut *mut c_void, alignment: usize, size: usize) -> c_int;
    fn free(address: *mut c_void);
}

struct Heap;

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mut address = core::ptr::null_mut();
        // A layout's alignment is a power of two. The function wants a multiple
        // of the pointer size as well.
        let status = unsafe { posix_memalign(&mut address, layout.align().max(16), layout.size()) };
        if status == 0 {
            address.cast()
        } else {
            core::ptr::null_mut()
        }
    }

    unsafe fn dealloc(&self, address: *mut u8, _: Layout) {
        unsafe { free(address.cast()) };
    }
}

#[global_allocator]
static HEAP: Heap = Heap;

/// The prebuilt `alloc` crate names this function in its unwind tables. Nothing
/// unwinds here, because a panic ends the title.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {
    panic!("unwinding is not supported");
}
