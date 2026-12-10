//! The player's conversion allocates nothing of its own (openspec AW.17): a
//! frame goes into the caller's buffer with the pass buffers on the stack. The
//! heap is counted by a thread-local counting allocator, which is why this is
//! an integration test: the library forbids `unsafe`.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use guac_bink::colour::{Range, rgba_len, to_rgba};
use guac_bink::{Frame, Plane};

struct Counting;

thread_local! {
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
}

fn note() {
    // try_with: the allocator also runs during thread teardown.
    let _ = ALLOCS.try_with(|n| n.set(n.get() + 1));
}

// SAFETY: every call forwards to `System` unchanged; the counter only observes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note();
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note();
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn plane(w: usize, h: usize, seed: usize) -> Plane {
    let mut p = Plane::padded(w, h, w + 16, h + 2);
    for y in 0..h {
        for (x, s) in p.row_mut(y).iter_mut().enumerate() {
            *s = (x * 7 + y * 13 + seed) as u8;
        }
    }
    p
}

#[test]
fn the_players_conversion_allocates_nothing() {
    // The discs' sizes, an odd one and one wider than two passes.
    for (w, h) in [(1280usize, 720usize), (1040, 620), (7, 5), (1100, 2)] {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let frame = Frame::new(plane(w, h, 0), plane(cw, ch, 40), plane(cw, ch, 90));
        let mut out = vec![0u8; rgba_len(&frame)];
        let before = ALLOCS.with(Cell::get);
        to_rgba(&frame, Range::Full, &mut out);
        to_rgba(&frame, Range::Limited, &mut out);
        let after = ALLOCS.with(Cell::get);
        assert_eq!(after - before, 0, "{w}x{h}: allocations in the conversion");
        assert!(
            out.as_chunks::<4>().0.iter().all(|p| p[3] == 255),
            "{w}x{h}"
        );
    }
    // The counter sees an allocation, so a 0 above means something.
    let before = ALLOCS.with(Cell::get);
    let v = std::hint::black_box(vec![1u8; 64]);
    assert!(ALLOCS.with(Cell::get) > before && v.len() == 64);
}
