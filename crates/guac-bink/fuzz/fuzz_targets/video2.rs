#![no_main]

//! (d) Bink 2 video: a `KB2` header whose revision an input byte picks among
//! `g`, `i` and `f`, a picture the container accepts (1 to 4,096 a side) and
//! any video flags, the rest as packets through `video::open` and the
//! `VideoDecoder` trait with the keyframe bits the input gives
//! (`common/input.rs` has the layout, `common/video.rs` the pass and what it
//! asserts). The bound is `video2::heap_bound`, and no decode allocates once
//! two frames have decoded. Two, not the one the decoder's docs promise
//! ("allocated on its first frame"): the record of a frame's slice bits is
//! a pair swapped on each frame, and the second of the pair takes its
//! capacity on the second decoded frame (AW.241). 1 once that is fixed.
//!
//! Revision `f` decodes here through the same pass (AW.14), held to the same
//! bound, which covers `revf::heap_bound`: both size the picture by the one
//! `Geometry`, and `revf`'s counts 32 bytes a macroblock where this counts
//! 64. On its seeds `f` allocates nothing after its first decoded frame, so
//! the two is `g` and `i`'s (AW.241).

use guac_bink::{Header, video2};
use libfuzzer_sys::fuzz_target;

#[path = "../common/heap.rs"]
mod heap;
#[path = "../common/input.rs"]
mod input;
#[path = "../common/video.rs"]
mod pass;

fuzz_target!(|data: &[u8]| {
    let input = input::Video::read2(data);
    let file = input::header(input.magic, input.width, input.height, input.flags, &[]);
    let h = Header::read(&file, file.len() as u64).expect("the built header reads");
    let bound = video2::heap_bound(input.width as usize, input.height as usize);
    pass::run(&h, input.packets, bound, 2);
});
