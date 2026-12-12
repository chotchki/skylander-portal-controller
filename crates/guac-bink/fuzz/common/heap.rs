//! A counting allocator for the fuzz targets, so a target holds a decode to
//! the heap bound guac-bink states and not only to "no panic". Every call
//! goes to the system allocator unchanged; thread-local counters keep the
//! live heap, its peak and the allocation calls (alloc, alloc_zeroed,
//! realloc). The library forbids `unsafe`, so the counting lives with the
//! caller, as in its `tests/properties.rs`.

// Each target reads the part it needs.
#![allow(dead_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
    static CALLS: Cell<u64> = const { Cell::new(0) };
}

fn called() {
    // try_with: the allocator also runs in thread teardown, after the
    // thread-locals are gone.
    let _ = CALLS.try_with(|c| c.set(c.get() + 1));
}

fn note(delta: isize) {
    let _ = LIVE.try_with(|live| {
        let now = live.get() + delta;
        live.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

// SAFETY: every call forwards to `System` unchanged; the counters only observe.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        called();
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            note(layout.size() as isize);
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        called();
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            note(layout.size() as isize);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        note(-(layout.size() as isize));
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        called();
        let new = unsafe { System.realloc(ptr, layout, new_size) };
        if !new.is_null() {
            note(new_size as isize - layout.size() as isize);
        }
        new
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

fn live() -> isize {
    LIVE.with(Cell::get)
}

fn calls() -> u64 {
    CALLS.with(Cell::get)
}

/// One measured stretch: [`Span::start`] before it, [`Span::end`] after.
/// Spans nest: an outer one still sees an inner one's peak.
pub struct Span {
    live: isize,
    calls: u64,
    outer_peak: isize,
}

/// [`Span::end`]'s measures, in bytes but for `calls`.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    /// The most heap held above the span's start.
    pub peak: usize,
    /// Heap held at the end less at the start (negative when it freed).
    pub kept: isize,
    /// alloc, alloc_zeroed and realloc calls, frees not counted.
    pub calls: u64,
}

impl Span {
    pub fn start() -> Span {
        let live = live();
        let outer_peak = PEAK.with(|p| p.replace(live));
        Span {
            live,
            calls: calls(),
            outer_peak,
        }
    }

    pub fn end(self) -> Seen {
        let peak = PEAK.with(Cell::get);
        PEAK.with(|p| p.set(self.outer_peak.max(peak)));
        Seen {
            peak: (peak - self.live).max(0) as usize,
            kept: live() - self.live,
            calls: calls() - self.calls,
        }
    }
}

/// One object's heap over calls interleaved with other work: what it holds
/// between its calls and the most it held during one. Sound while only the
/// object allocates inside its own spans.
#[derive(Debug, Default, Clone, Copy)]
pub struct Held {
    pub now: isize,
    pub most: usize,
}

impl Held {
    /// Adds one of the object's calls; answers its allocation calls.
    pub fn add(&mut self, seen: Seen) -> u64 {
        self.most = self.most.max(self.now.max(0) as usize + seen.peak);
        self.now += seen.kept;
        seen.calls
    }
}
