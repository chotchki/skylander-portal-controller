//! A Bink decoder of our own (openspec AW): the container both families share,
//! Bink Audio, Bink 1 video and Bink 2 video, written from the pages under
//! docs/native/bink/ and from nothing else (design decision 1; the README there
//! says what that is and isn't).
//!
//! Pure and pull-shaped (design decision 3). The caller reads the file:
//! [`Header::read`] takes a prefix and the file's length and answers with the
//! header or the prefix length it needs, [`Header::frame_range`] says which
//! bytes make frame `i` (always inside the file), and [`Header::split_frame`]
//! cuts them into one audio packet a track and the video packet, which go to a
//! decoder from [`video::open`] or [`audio::open`]. No I/O, no `unsafe`, no
//! dependencies; every allocation is bounded by the input or by the declared
//! picture (design decision 4), and so is every range the API hands out.
//! Anything else is an [`Error`] naming the layer, the field and where.
//!
//! The scaffold (AW.7) is the container, the bit reader, the frame type, the
//! decoder seams and, under `test-fixtures`, the writers and the tables check.
//! [`audio_dct`] is Bink Audio's DCT decoder (AW.9), [`video1`] the Bink 1
//! revision `i` decoder (AW.10), [`video2`] the Bink 2 decoder for revisions
//! `g` and `i` (AW.11, AW.12) and [`colour`] a decoded frame as RGBA for a
//! player (AW.17). Bink 2 revision `f` is refused by name until AW.14;
//! `video::open` and `audio::open` say what opens and what is refused. Under
//! `harness` (AW.8), the comparison against a reference decoder: [`compare`]
//! is pure, [`harness`] runs the reference and reads the file, the one place
//! in the crate with I/O, which nothing that ships turns on.

#![forbid(unsafe_code)]

pub mod audio;
pub mod audio_dct;
pub mod bits;
pub mod colour;
#[cfg(any(test, feature = "harness"))]
pub mod compare;
pub mod container;
mod error;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures;
pub mod frame;
#[cfg(feature = "harness")]
pub mod harness;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod tables;
pub mod video;
pub mod video1;
pub mod video2;

pub use audio::AudioDecoder;
pub use container::{AudioPacket, FrameAudio, FrameEntry, FrameParts, Header, Seconds, Track};
pub use error::{At, Error, Family, Kind, Layer};
pub use frame::{Frame, Plane};
pub use video::VideoDecoder;
