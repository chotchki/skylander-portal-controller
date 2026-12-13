#![no_main]

//! (d) Bink 2 video: a `KB2` header whose revision an input byte picks among
//! `g`, `i` and `f`, a picture the container accepts (1 to 4,096 a side) and
//! any video flags, the rest as packets through `video::open` and the
//! `VideoDecoder` trait with the keyframe bits the input gives
//! (`common/input.rs` has the layout, `common/video.rs` the pass and what it
//! asserts). Each revision is held to its own decoder's bound:
//! `video2::heap_bound` for `g` and `i`, `revf::heap_bound` for `f`, which
//! counts 32 bytes a macroblock where `video2`'s counts 64. No decode
//! allocates once one frame has decoded, as the decoders' docs promise
//! ("allocated on its first frame"): the frame record's pair is sized on the
//! first decode since AW.241.

use guac_bink::Header;
use guac_bink::video2::{self, revf};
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
    let (w, ht) = (input.width as usize, input.height as usize);
    let bound = match input.magic[3] {
        b'f' => revf::heap_bound(w, ht),
        _ => video2::heap_bound(w, ht),
    };
    pass::run(&h, input.packets, bound, 1);
});
