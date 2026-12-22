//! Proves that no function allocates. One test, because the counter is shared.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is passed on to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if COUNT.get() {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: the caller keeps `alloc`'s contract.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller keeps `dealloc`'s contract.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

// Only this test's thread counts; the test harness allocates on its own.
thread_local!(static COUNT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

#[test]
#[cfg_attr(miri, ignore = "slow there, and the ordinary run covers it")]
fn nothing_allocates() {
    let data = vec![7u8; 1 << 16];
    COUNT.set(true);
    for len in [0, 1, 8, 100, 300, 5000, 1 << 16] {
        let crc = bytesum::crc32c(black_box(&data[..len]));
        black_box(bytesum::crc32c_combine(crc, bytesum::crc32c_append(crc, &data), len as u64));
    }
    COUNT.set(false);
    assert_eq!(ALLOCATIONS.load(Ordering::Relaxed), 0);
}
