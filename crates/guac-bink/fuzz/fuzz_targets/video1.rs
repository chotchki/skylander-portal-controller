#![no_main]

//! (c) Bink 1 video: a `BIKi` header built from the input's first bytes (a
//! picture the container accepts, 1 to 4,096 a side, and any video flags),
//! the rest as packets through `video::open` and the `VideoDecoder` trait,
//! each with the keyframe bit its `ctl` byte gives (`common/input.rs` has
//! the layout, `common/video.rs` the pass and what it asserts). The decoder
//! opens at video flags 0 and even sides alone (video1.md, Scope: every flag
//! bit and an odd side are refused), so a mutated head mostly reaches
//! `open`'s refusals; the seeds hold flags 0 and even sides, and the
//! coverage is in the packets. The bound is
//! `video1::heap_bound`, and no decode call allocates (settled at 0): the
//! decoder takes its whole heap at open.

use guac_bink::{Header, video1};
use libfuzzer_sys::fuzz_target;

#[path = "../common/heap.rs"]
mod heap;
#[path = "../common/input.rs"]
mod input;
#[path = "../common/video.rs"]
mod pass;

fuzz_target!(|data: &[u8]| {
    let input = input::Video::read1(data);
    let file = input::header(input.magic, input.width, input.height, input.flags, &[]);
    let h = Header::read(&file, file.len() as u64).expect("the built header reads");
    pass::run(&h, input.packets, video1::heap_bound(&h), 0);
});
