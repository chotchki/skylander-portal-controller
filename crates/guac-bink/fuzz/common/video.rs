//! The video targets' shared pass: a decoder from `video::open` for a built
//! header, each packet through the `VideoDecoder` trait with its keyframe
//! bit, a second decoder fed only the packets the first took.
//!
//! Asserted, from video.rs's trait docs and each decoder's heap doc: a frame
//! has the header's size and planes no wider or taller than it; a refusal
//! names no frame number and leaves the decoder so the next packet decodes as
//! if it never came (the second decoder's planes equal, row by row); the
//! first decoder never holds more than `bound` between or during its calls,
//! and once it has decoded `settled` frames no decode makes an allocation
//! call (each target says why its number).

// Each target reads the part it needs.
#![allow(dead_code)]

use guac_bink::{Frame, Header, video};

use crate::heap::{Held, Span};
use crate::input::Packets;

fn same_picture(a: &Frame, b: &Frame) -> bool {
    a.planes().iter().zip(b.planes()).all(|(p, q)| {
        (p.width(), p.height()) == (q.width(), q.height())
            && (0..p.height()).all(|y| p.row(y) == q.row(y))
    })
}

pub fn run(header: &Header, packets: Packets<'_>, bound: usize, settled: usize) {
    let (width, height) = (header.width() as usize, header.height() as usize);
    let mut held = Held::default();
    let span = Span::start();
    let opened = video::open(header);
    held.add(span.end());
    // A refused header is an Err, which is all a refusal promises here.
    let Ok(mut a) = opened else { return };
    assert!(held.most <= bound, "open held {} past {bound}", held.most);
    let mut b = video::open(header).expect("a second open of the same header");
    let mut decoded = 0;
    for (ctl, packet) in packets {
        let keyframe = ctl & 1 == 1;
        let span = Span::start();
        let got = a.decode(packet, keyframe);
        let made = held.add(span.end());
        assert!(held.most <= bound, "held {} past {bound}", held.most);
        if decoded >= settled {
            assert_eq!(made, 0, "a decode after frame {settled} allocated");
        }
        match got {
            Ok(frame) => {
                decoded += 1;
                assert_eq!((frame.width(), frame.height()), (width, height));
                for p in frame.planes() {
                    assert!(p.width() <= width && p.height() <= height);
                    assert!(p.stride() >= p.width() && p.rows() >= p.height());
                    assert!(p.data().len() >= p.stride() * p.rows());
                }
                let again = b
                    .decode(packet, keyframe)
                    .expect("refused by a decoder that never saw the refusals");
                assert!(
                    same_picture(frame, again),
                    "a refused packet changed what came after it"
                );
            }
            Err(e) => assert_eq!(e.frame(), None, "{e}"),
        }
    }
}
