//! A small, fast memory allocator for the CLI (std-only replacement for mimalloc/jemalloc).
//!
//! The compiler makes hundreds of thousands of small, short-lived allocations per compilation (AST nodes, names,
//! vectors). The system allocator (HeapAlloc on Windows) is comparatively slow for this pattern: with this allocator,
//! a compilation is about 25% faster.
//!
//! Design: requests of up to `MAX_SMALL` bytes with an alignment of at most 16 are rounded up to a multiple of 16
//! (one size class per multiple), and served from per-thread free lists, refilled by carving 256 KiB slabs obtained from
//! the system allocator. Freed small blocks go back to the free list of the freeing thread (memory has no thread
//! affinity, so this is fine). Slabs are never returned to the system: the memory high-water mark is kept for reuse,
//! which suits a compiler process. Everything else goes to the system allocator.
//!
//! Opt-in: the CLI (`main.rs`) installs it with `#[global_allocator]`; the library does not force it on its users. The
//! WebAssembly build keeps Rust's default allocator (dlmalloc), which measured faster there than this one.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr;

const GRANULE: usize = 16;
const MAX_SMALL: usize = 1024;
const NB_CLASSES: usize = MAX_SMALL / GRANULE;
const SLAB_SIZE: usize = 256 * 1024;

struct ThreadPools {
    /// Head of the free list of each size class (each free block stores the next pointer in its first word).
    free_lists: [Cell<*mut u8>; NB_CLASSES],
    /// Remaining part of the current slab.
    bump: Cell<*mut u8>,
    bump_end: Cell<*mut u8>,
}

thread_local! {
    //Const-initialized and without destructor: accessing it never allocates (required inside an allocator).
    static POOLS: ThreadPools = const {
        ThreadPools {
            free_lists: [const { Cell::new(ptr::null_mut()) }; NB_CLASSES],
            bump: Cell::new(ptr::null_mut()),
            bump_end: Cell::new(ptr::null_mut()),
        }
    };
}

/// Size class index of a small allocation (`size` in 1..=MAX_SMALL).
#[inline]
fn class_of(size: usize) -> usize {
    (size.max(1) + GRANULE - 1) / GRANULE - 1
}

#[inline]
fn is_small(layout: &Layout) -> bool {
    layout.size() <= MAX_SMALL && layout.align() <= GRANULE
}

pub struct OverpyAllocator;

unsafe impl GlobalAlloc for OverpyAllocator {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !is_small(&layout) {
            return System.alloc(layout);
        }
        let class = class_of(layout.size());
        POOLS.with(|pools| {
            let head = pools.free_lists[class].get();
            if !head.is_null() {
                //Pop the free list
                pools.free_lists[class].set(*(head as *mut *mut u8));
                return head;
            }
            let block_size = (class + 1) * GRANULE;
            let mut bump = pools.bump.get();
            if bump.is_null() || (pools.bump_end.get() as usize) - (bump as usize) < block_size {
                //New slab (the rest of the previous one is abandoned: at most MAX_SMALL bytes)
                let slab = System.alloc(Layout::from_size_align_unchecked(SLAB_SIZE, GRANULE));
                if slab.is_null() {
                    return ptr::null_mut();
                }
                bump = slab;
                pools.bump_end.set(slab.add(SLAB_SIZE));
            }
            pools.bump.set(bump.add(block_size));
            bump
        })
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if !is_small(&layout) {
            System.dealloc(ptr, layout);
            return;
        }
        let class = class_of(layout.size());
        POOLS.with(|pools| {
            //Push on the free list
            *(ptr as *mut *mut u8) = pools.free_lists[class].get();
            pools.free_lists[class].set(ptr);
        });
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
        if is_small(&layout) && is_small(&new_layout) && class_of(layout.size()) == class_of(new_size) {
            //Same block size: nothing to do
            return ptr;
        }
        if !is_small(&layout) && !is_small(&new_layout) {
            return System.realloc(ptr, layout, new_size);
        }
        let new_ptr = self.alloc(new_layout);
        if !new_ptr.is_null() {
            ptr::copy_nonoverlapping(ptr, new_ptr, layout.size().min(new_size));
            self.dealloc(ptr, layout);
        }
        new_ptr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alloc_free_reuse_and_realloc() {
        let a = OverpyAllocator;
        unsafe {
            let l24 = Layout::from_size_align(24, 8).unwrap();
            let p1 = a.alloc(l24);
            let p2 = a.alloc(l24);
            assert!(!p1.is_null() && !p2.is_null() && p1 != p2);
            assert_eq!(p1 as usize % 16, 0);
            ptr::write_bytes(p1, 0xAB, 24);
            a.dealloc(p1, l24);
            //Same class (17..32 bytes): the freed block is reused
            let p3 = a.alloc(Layout::from_size_align(32, 16).unwrap());
            assert_eq!(p3, p1);
            //Grow within the class, then out of it: content is kept
            ptr::write_bytes(p3, 7, 32);
            let p4 = a.realloc(p3, Layout::from_size_align(32, 16).unwrap(), 30);
            assert_eq!(p4, p3);
            let p5 = a.realloc(p4, Layout::from_size_align(30, 16).unwrap(), 2000);
            assert_eq!(std::slice::from_raw_parts(p5, 30), &[7u8; 30][..]);
            let p6 = a.realloc(p5, Layout::from_size_align(2000, 16).unwrap(), 100);
            assert_eq!(std::slice::from_raw_parts(p6, 30), &[7u8; 30][..]);
            a.dealloc(p6, Layout::from_size_align(100, 16).unwrap());
            a.dealloc(p2, l24);
            //Over-aligned requests go to the system allocator
            let big_align = Layout::from_size_align(64, 64).unwrap();
            let p7 = a.alloc(big_align);
            assert_eq!(p7 as usize % 64, 0);
            a.dealloc(p7, big_align);
        }
    }

    #[test]
    fn many_allocations_across_slabs() {
        let a = OverpyAllocator;
        unsafe {
            let mut blocks = Vec::new();
            for i in 0..100_000usize {
                let size = 1 + i % MAX_SMALL;
                let layout = Layout::from_size_align(size, 8).unwrap();
                let p = a.alloc(layout);
                ptr::write_bytes(p, (i % 251) as u8, size);
                blocks.push((p, layout, (i % 251) as u8));
            }
            for (p, layout, v) in blocks.iter() {
                assert!(std::slice::from_raw_parts(*p, layout.size()).iter().all(|b| b == v));
            }
            for (p, layout, _) in blocks {
                a.dealloc(p, layout);
            }
        }
    }
}
