//! The comparison harness's pure core (AW.8, design decision 5): one decoded
//! frame against the reference's raw bytes for it, and decoded sound against
//! the reference's. No I/O; [`crate::harness`] streams both sides into here.
//!
//! A picture answers equal or its first differing sample (plane, position,
//! both values, the 8 by 8 block and the 32 by 32 macroblock it falls in) plus
//! how many samples differ and by how much at most, plane by plane. Sound
//! answers both sample counts, the largest difference, the first sample past
//! a tolerance and the largest distance as 16-bit; a stream's first few
//! samples a channel may have a looser tolerance of their own, and the verdict
//! is audio.md's three-clause pass (What was checked).

use std::fmt;

use crate::audio::sample_to_i16;
use crate::frame::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaneName {
    Y,
    U,
    V,
}

impl PlaneName {
    /// In the order the frame and the reference's bytes hold them.
    pub const ALL: [PlaneName; 3] = [PlaneName::Y, PlaneName::U, PlaneName::V];

    /// Luma samples one of this plane's samples spans, across and down: 1 for
    /// Y, 2 for the chroma planes of 4:2:0.
    pub fn step(self) -> usize {
        match self {
            PlaneName::Y => 1,
            PlaneName::U | PlaneName::V => 2,
        }
    }
}

impl fmt::Display for PlaneName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            PlaneName::Y => "Y",
            PlaneName::U => "U",
            PlaneName::V => "V",
        })
    }
}

/// The reference's raw frame: Y, then U, then V, each plane's rows packed
/// with no padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawLayout {
    planes: [(usize, usize); 3],
}

impl RawLayout {
    /// What `-pix_fmt yuv420p` writes for a `width` by `height` picture: the
    /// chroma planes half the size, rounded up. Measured on FFmpeg 9.0.2's
    /// synthetic source (2026-12-10): 33 by 17 gives 867 bytes a frame, 7 by 5
    /// gives 59 and 1040 by 620 gives 967,200.
    pub fn yuv420p(width: usize, height: usize) -> Self {
        let chroma = (width.div_ceil(2), height.div_ceil(2));
        RawLayout {
            planes: [(width, height), chroma, chroma],
        }
    }

    /// A plane's (width, height).
    pub fn plane(&self, p: PlaneName) -> (usize, usize) {
        self.planes[p as usize]
    }

    pub fn planes(&self) -> [(usize, usize); 3] {
        self.planes
    }

    /// Bytes in one frame: no padding, so this is what one read takes.
    pub fn frame_len(&self) -> usize {
        self.planes.iter().map(|(w, h)| w * h).sum()
    }
}

/// One differing sample, with what a lane fixes from: where it is and both
/// values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub plane: PlaneName,
    /// In the plane's own samples.
    pub x: usize,
    pub y: usize,
    pub ours: u8,
    pub theirs: u8,
}

impl Mismatch {
    /// The 8 by 8 block of its own plane it falls in, as (column, row).
    pub fn block(&self) -> (usize, usize) {
        (self.x / 8, self.y / 8)
    }

    /// The 32 by 32 luma macroblock it falls in, as (column, row). A chroma
    /// sample's position is doubled first, so for U and V this is the 16 by 16
    /// chroma area over the same part of the picture.
    pub fn macroblock(&self) -> (usize, usize) {
        let s = self.plane.step();
        (self.x * s / 32, self.y * s / 32)
    }
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (bx, by) = self.block();
        let (mx, my) = self.macroblock();
        write!(
            f,
            "{} plane at ({}, {}): ours {}, theirs {}; 8x8 block ({bx}, {by}) of the {} plane, \
             32x32 macroblock ({mx}, {my})",
            self.plane, self.x, self.y, self.ours, self.theirs, self.plane
        )
    }
}

/// One plane's tally over a whole frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaneDiff {
    /// Samples that differ.
    pub differing: u64,
    /// The largest absolute difference, 0 when none differ.
    pub largest: u8,
}

/// A frame against the reference's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameDiff {
    /// The first differing sample in plane order, then row by row.
    pub first: Option<Mismatch>,
    /// Y, U, V.
    pub planes: [PlaneDiff; 3],
}

impl FrameDiff {
    pub fn is_equal(&self) -> bool {
        self.first.is_none()
    }
}

impl fmt::Display for FrameDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.first {
            None => f.write_str("equal")?,
            Some(m) => write!(f, "{m}")?,
        }
        f.write_str("; samples differing")?;
        for (name, p) in PlaneName::ALL.iter().zip(&self.planes) {
            write!(f, " {name} {}", p.differing)?;
            if p.differing > 0 {
                write!(f, " (largest {})", p.largest)?;
            }
        }
        Ok(())
    }
}

/// Our planes aren't the size the reference's are, so no sample compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeMismatch {
    /// (width, height) of Y, U and V.
    pub ours: [(usize, usize); 3],
    pub theirs: [(usize, usize); 3],
}

impl fmt::Display for ShapeMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |p: &[(usize, usize); 3]| {
            p.iter()
                .map(|(w, h)| format!("{w}x{h}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        write!(
            f,
            "planes are {} in ours and {} in the reference's",
            show(&self.ours),
            show(&self.theirs)
        )
    }
}

/// Compares our frame with the reference's bytes for it, every sample of
/// every plane (what each plane shows; a decoder's padding is never read).
///
/// # Panics
/// When `theirs` isn't `layout`'s frame length: the caller reads exactly one
/// frame, so that is a harness bug.
pub fn compare_frame(
    ours: &Frame,
    theirs: &[u8],
    layout: RawLayout,
) -> Result<FrameDiff, ShapeMismatch> {
    assert_eq!(
        theirs.len(),
        layout.frame_len(),
        "the reference's frame is not one frame of the layout"
    );
    let shapes = ours.planes().each_ref().map(|p| (p.width(), p.height()));
    if shapes != layout.planes {
        return Err(ShapeMismatch {
            ours: shapes,
            theirs: layout.planes,
        });
    }
    let mut diff = FrameDiff::default();
    let mut at = 0;
    for (k, name) in PlaneName::ALL.into_iter().enumerate() {
        let plane = &ours.planes()[k];
        let (w, h) = layout.planes[k];
        for y in 0..h {
            let mine = plane.row(y);
            let row = &theirs[at..at + w];
            at += w;
            if mine == row {
                continue;
            }
            for (x, (&a, &b)) in mine.iter().zip(row).enumerate() {
                if a == b {
                    continue;
                }
                let d = &mut diff.planes[k];
                d.differing += 1;
                d.largest = d.largest.max(a.abs_diff(b));
                if diff.first.is_none() {
                    diff.first = Some(Mismatch {
                        plane: name,
                        x,
                        y,
                        ours: a,
                        theirs: b,
                    });
                }
            }
        }
    }
    Ok(diff)
}

/// One step of 16-bit sound in float units: full scale over 32,768. A float
/// difference in steps is not the delta spec's 16-bit distance ("within 1"):
/// two values 0.6 of a step apart can round 1 apart, and 1.2 apart, 2.
/// [`SoundDiff::largest_i16`] is that distance.
pub const STEP_16: f64 = 1.0 / 32_768.0;

/// One value of interleaved sound past the tolerance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundMismatch {
    /// Its place in the interleaved stream.
    pub index: u64,
    pub channels: u16,
    pub ours: f32,
    pub theirs: f32,
}

impl SoundMismatch {
    /// The index is interleaved, so this divides it by the channel count.
    pub fn sample(&self) -> u64 {
        self.index / u64::from(self.channels.max(1))
    }

    pub fn channel(&self) -> u16 {
        (self.index % u64::from(self.channels.max(1))) as u16
    }
}

impl fmt::Display for SoundMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "sample {} of channel {}: ours {:e}, theirs {:e}",
            self.sample(),
            self.channel(),
            self.ours,
            self.theirs
        )
    }
}

/// Sound against the reference's, both whole streams.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundDiff {
    /// Values (all channels) in our stream and in the reference's.
    pub ours: u64,
    pub theirs: u64,
    pub channels: u16,
    /// The largest absolute difference over the values both have, in float
    /// units; infinite when either side gave a NaN.
    pub largest: f64,
    /// Where [`largest`](Self::largest) first occurs; `None` when no value
    /// differs.
    pub largest_at: Option<SoundMismatch>,
    /// The largest difference past the head (every value when `head` is 0).
    pub largest_past_head: f64,
    pub largest_past_head_at: Option<SoundMismatch>,
    /// The reference's largest magnitude over the values compared: audio.md
    /// scales its pass's float bounds by `max(1, peak)` on every track.
    pub peak: f64,
    pub tolerance: f64,
    /// Samples a channel at the stream's start judged against
    /// `head_tolerance` instead of `tolerance`.
    pub head: u64,
    pub head_tolerance: f64,
    /// The first value further than its tolerance.
    pub first_over: Option<SoundMismatch>,
    /// The largest distance between the two as 16-bit samples by audio.md's
    /// rule ([`crate::audio::sample_to_i16`]), where it first occurs, and how
    /// many values are more than 1 apart: the delta spec's "within 1". Blind
    /// past full scale, where both sides clamp; the tolerances aren't.
    pub largest_i16: u32,
    pub largest_i16_at: Option<SoundMismatch>,
    pub over_i16: u64,
}

impl SoundDiff {
    /// audio.md's pass (What was checked), its three clauses: the same
    /// length, nothing past its float tolerance, and every value within 1 of
    /// the reference's as 16-bit, each side by section 7's rule. The float
    /// tolerances are taken as given: the page scales them by `max(1, peak)`,
    /// which a caller does by passing scaled ones (the harness passes them
    /// unscaled, stricter on the discs' louder tracks).
    pub fn is_equal(&self) -> bool {
        self.ours == self.theirs && self.first_over.is_none() && self.largest_i16 <= 1
    }

    /// `head_tolerance` for a channel's first `head` samples, `tolerance`
    /// past them.
    pub fn tolerance_at(&self, m: &SoundMismatch) -> f64 {
        if m.sample() < self.head {
            self.head_tolerance
        } else {
            self.tolerance
        }
    }

    /// [`largest`](Self::largest) in steps of 16-bit sound.
    pub fn largest_16bit(&self) -> f64 {
        self.largest / STEP_16
    }

    /// Rounded down: a stream cut inside a sample frame counts the whole ones.
    pub fn samples_per_channel(&self) -> (u64, u64) {
        let c = u64::from(self.channels.max(1));
        (self.ours / c, self.theirs / c)
    }
}

impl fmt::Display for SoundDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (ours, theirs) = self.samples_per_channel();
        if ours == theirs {
            write!(f, "{ours} samples a channel each")?;
        } else {
            write!(f, "ours {ours} samples a channel, the reference's {theirs}")?;
        }
        write!(
            f,
            ", largest difference {:.3} of a 16-bit step",
            self.largest_16bit()
        )?;
        if let Some(m) = &self.first_over {
            write!(f, ", first past {:e}: {m}", self.tolerance_at(m))?;
        }
        if let (true, Some(m)) = (self.largest_i16 > 1, &self.largest_i16_at) {
            write!(f, ", {} apart as 16-bit at {m}", self.largest_i16)?;
        }
        Ok(())
    }
}

/// Compares sound fed in pieces: our next values and the reference's next
/// values, the same number of each.
#[derive(Debug, Clone)]
pub struct SoundCompare {
    channels: u16,
    tolerance: f64,
    head: u64,
    head_tolerance: f64,
    compared: u64,
    largest: f64,
    largest_at: Option<SoundMismatch>,
    largest_past_head: f64,
    largest_past_head_at: Option<SoundMismatch>,
    peak: f64,
    first_over: Option<SoundMismatch>,
    largest_i16: u32,
    largest_i16_at: Option<SoundMismatch>,
    over_i16: u64,
}

/// Whether `t` can be a sound tolerance: finite and 0 or more. A NaN or an
/// infinity would call any two sounds of one length equal, a negative one any
/// two different.
pub fn tolerance_ok(t: f64) -> bool {
    t.is_finite() && t >= 0.0
}

impl SoundCompare {
    /// `tolerance` in float units: a value further than it is a mismatch.
    /// `channels` 0 is taken as 1 wherever it divides.
    ///
    /// # Panics
    /// On a tolerance [`tolerance_ok`] refuses: the caller passed it, so that
    /// is a harness bug (the front ends refuse one at their arguments).
    pub fn new(channels: u16, tolerance: f64) -> Self {
        assert!(
            tolerance_ok(tolerance),
            "the sound tolerance is {tolerance}: a finite number of 0 or more"
        );
        SoundCompare {
            channels,
            tolerance,
            head: 0,
            head_tolerance: tolerance,
            compared: 0,
            largest: 0.0,
            largest_at: None,
            largest_past_head: 0.0,
            largest_past_head_at: None,
            peak: 0.0,
            first_over: None,
            largest_i16: 0,
            largest_i16_at: None,
            over_i16: 0,
        }
    }

    /// The stream's first `samples` samples a channel judged against
    /// `tolerance` instead: audio.md's pass is looser at a track's first 4,
    /// where FFmpeg's own rounding peaks (its section 6).
    ///
    /// # Panics
    /// On a tolerance [`tolerance_ok`] refuses, as [`SoundCompare::new`].
    pub fn with_head(mut self, samples: u64, tolerance: f64) -> Self {
        assert!(
            tolerance_ok(tolerance),
            "the head's sound tolerance is {tolerance}: a finite number of 0 or more"
        );
        self.head = samples;
        self.head_tolerance = tolerance;
        self
    }

    /// # Panics
    /// When the two pieces differ in length.
    pub fn feed(&mut self, ours: &[f32], theirs: &[f32]) {
        assert_eq!(ours.len(), theirs.len(), "pieces of unequal length");
        for (&a, &b) in ours.iter().zip(theirs) {
            let d = (f64::from(a) - f64::from(b)).abs();
            let d = if d.is_nan() { f64::INFINITY } else { d };
            let here = SoundMismatch {
                index: self.compared,
                channels: self.channels,
                ours: a,
                theirs: b,
            };
            if d > self.largest {
                self.largest = d;
                self.largest_at = Some(here);
            }
            let in_head = here.sample() < self.head;
            if !in_head && d > self.largest_past_head {
                self.largest_past_head = d;
                self.largest_past_head_at = Some(here);
            }
            self.peak = self.peak.max(f64::from(b).abs());
            let tolerance = if in_head {
                self.head_tolerance
            } else {
                self.tolerance
            };
            if d > tolerance && self.first_over.is_none() {
                self.first_over = Some(here);
            }
            let q = (i32::from(sample_to_i16(a)) - i32::from(sample_to_i16(b))).unsigned_abs();
            if q > self.largest_i16 {
                self.largest_i16 = q;
                self.largest_i16_at = Some(here);
            }
            self.over_i16 += u64::from(q > 1);
            self.compared += 1;
        }
    }

    pub fn compared(&self) -> u64 {
        self.compared
    }

    pub fn first_over(&self) -> Option<&SoundMismatch> {
        self.first_over.as_ref()
    }

    /// Values so far more than 1 apart as 16-bit: [`SoundDiff::is_equal`]'s
    /// third clause, failed once this is past 0.
    pub fn over_i16(&self) -> u64 {
        self.over_i16
    }

    /// The largest difference so far, in float units.
    pub fn largest(&self) -> f64 {
        self.largest
    }

    /// The result, given each stream's whole length in values.
    pub fn finish(self, ours: u64, theirs: u64) -> SoundDiff {
        SoundDiff {
            ours,
            theirs,
            channels: self.channels,
            largest: self.largest,
            largest_at: self.largest_at,
            largest_past_head: self.largest_past_head,
            largest_past_head_at: self.largest_past_head_at,
            peak: self.peak,
            tolerance: self.tolerance,
            head: self.head,
            head_tolerance: self.head_tolerance,
            first_over: self.first_over,
            largest_i16: self.largest_i16,
            largest_i16_at: self.largest_i16_at,
            over_i16: self.over_i16,
        }
    }
}

/// Two whole interleaved streams: the values both have, compared.
pub fn compare_sound(ours: &[f32], theirs: &[f32], channels: u16, tolerance: f64) -> SoundDiff {
    let n = ours.len().min(theirs.len());
    let mut c = SoundCompare::new(channels, tolerance);
    c.feed(&ours[..n], &theirs[..n]);
    c.finish(ours.len() as u64, theirs.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Plane;

    /// A plane with distinct samples and padding filled with 0xee, so reading
    /// padding shows up as a difference.
    fn plane(w: usize, h: usize, stride: usize, rows: usize, seed: u8) -> Plane {
        let mut p = Plane::padded(w, h, stride, rows);
        p.data_mut().fill(0xee);
        for y in 0..h {
            for (x, s) in p.row_mut(y).iter_mut().enumerate() {
                *s = seed.wrapping_add((x + 5 * y) as u8);
            }
        }
        p
    }

    fn frame(w: usize, h: usize) -> Frame {
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        Frame::new(
            plane(w, h, w + 3, h + 2, 0),
            plane(cw, ch, cw + 1, ch + 4, 100),
            plane(cw, ch, cw + 2, ch, 200),
        )
    }

    fn raw(f: &Frame) -> Vec<u8> {
        let mut out = Vec::new();
        f.write_i420(&mut out);
        out
    }

    #[test]
    fn yuv420p_rounds_chroma_up_as_measured() {
        let l = RawLayout::yuv420p(33, 17);
        assert_eq!(l.planes(), [(33, 17), (17, 9), (17, 9)]);
        assert_eq!(l.plane(PlaneName::U), (17, 9));
        assert_eq!(l.plane(PlaneName::Y), (33, 17));
        assert_eq!(l.frame_len(), 867);
        assert_eq!(RawLayout::yuv420p(7, 5).frame_len(), 59);
        assert_eq!(RawLayout::yuv420p(1040, 620).frame_len(), 967_200);
        assert_eq!(RawLayout::yuv420p(1280, 720).frame_len(), 1_382_400);
    }

    #[test]
    fn equal_frames_are_equal_whatever_the_padding() {
        let f = frame(33, 17);
        let d = compare_frame(&f, &raw(&f), RawLayout::yuv420p(33, 17)).unwrap();
        assert!(d.is_equal());
        assert_eq!(d, FrameDiff::default());
        assert_eq!(d.to_string(), "equal; samples differing Y 0 U 0 V 0", "{d}");
    }

    #[test]
    fn the_first_mismatch_is_in_plane_order_then_row_by_row_with_every_count() {
        let f = frame(40, 36);
        let layout = RawLayout::yuv420p(40, 36);
        let (yl, cl) = (40 * 36, 20 * 18);
        let mut theirs = raw(&f);
        // V first in the buffer order we break, to show plane order wins.
        theirs[yl + cl + 3] = theirs[yl + cl + 3].wrapping_add(9);
        // U at (17, 9), then later on the same row and on a later row.
        let at = |x: usize, y: usize| yl + y * 20 + x;
        let ours_u = f.u().row(9)[17];
        theirs[at(17, 9)] = ours_u.wrapping_add(1);
        theirs[at(19, 9)] = theirs[at(19, 9)].wrapping_sub(4);
        theirs[at(2, 10)] = theirs[at(2, 10)].wrapping_sub(2);
        let d = compare_frame(&f, &theirs, layout).unwrap();
        assert!(!d.is_equal());
        let m = d.first.unwrap();
        assert_eq!(
            m,
            Mismatch {
                plane: PlaneName::U,
                x: 17,
                y: 9,
                ours: ours_u,
                theirs: ours_u.wrapping_add(1)
            }
        );
        assert_eq!(m.block(), (2, 1));
        assert_eq!(m.macroblock(), (1, 0), "U (17, 9) is luma (34, 18)");
        assert_eq!(
            d.planes,
            [
                PlaneDiff::default(),
                PlaneDiff {
                    differing: 3,
                    largest: 4
                },
                PlaneDiff {
                    differing: 1,
                    largest: 9
                }
            ]
        );
        assert_eq!(
            d.to_string(),
            format!(
                "U plane at (17, 9): ours {ours_u}, theirs {}; 8x8 block (2, 1) of the U plane, \
                 32x32 macroblock (1, 0); samples differing Y 0 U 3 (largest 4) V 1 (largest 9)",
                ours_u + 1
            )
        );
    }

    #[test]
    fn a_luma_mismatch_names_its_block_and_macroblock_unscaled() {
        let f = frame(80, 72);
        let mut theirs = raw(&f);
        let i = 70 * 80 + 65;
        theirs[i] ^= 0x80;
        let d = compare_frame(&f, &theirs, RawLayout::yuv420p(80, 72)).unwrap();
        let m = d.first.unwrap();
        assert_eq!((m.plane, m.x, m.y), (PlaneName::Y, 65, 70));
        assert_eq!(m.block(), (8, 8));
        assert_eq!(m.macroblock(), (2, 2));
        assert_eq!(d.planes[0].largest, 0x80);
        // The other planes' first samples of a row, so a mismatch at x 0 of a
        // later row also counts.
        // V row 16 is luma row 32: the first chroma row of macroblock row 1.
        let mut theirs = raw(&f);
        theirs[80 * 72 + 40 * 36 + 40 * 16] ^= 1;
        let d = compare_frame(&f, &theirs, RawLayout::yuv420p(80, 72)).unwrap();
        let m = d.first.unwrap();
        assert_eq!((m.plane, m.x, m.y), (PlaneName::V, 0, 16));
        assert_eq!(m.block(), (0, 2));
        assert_eq!(m.macroblock(), (0, 1), "V row 16 is luma row 32");
        assert_eq!(d.planes[2].differing, 1);
    }

    #[test]
    fn planes_of_another_size_are_a_shape_mismatch() {
        // A decoder that rounded chroma down on an odd size.
        let f = Frame::new(
            plane(33, 17, 33, 17, 0),
            plane(16, 8, 16, 8, 0),
            plane(16, 8, 16, 8, 0),
        );
        let layout = RawLayout::yuv420p(33, 17);
        let e = compare_frame(&f, &vec![0; layout.frame_len()], layout).unwrap_err();
        assert_eq!(e.ours, [(33, 17), (16, 8), (16, 8)]);
        assert_eq!(e.theirs, [(33, 17), (17, 9), (17, 9)]);
        assert_eq!(
            e.to_string(),
            "planes are 33x17, 16x8, 16x8 in ours and 33x17, 17x9, 17x9 in the reference's"
        );
    }

    #[test]
    #[should_panic(expected = "not one frame")]
    fn a_short_reference_frame_is_a_harness_bug() {
        let f = frame(8, 8);
        let _ = compare_frame(&f, &[0; 10], RawLayout::yuv420p(8, 8));
    }

    #[test]
    fn equal_sound_is_equal() {
        let s = [0.0, 0.5, -0.25, 1.0];
        let d = compare_sound(&s, &s, 2, 0.0);
        assert!(d.is_equal());
        assert_eq!((d.ours, d.theirs, d.largest), (4, 4, 0.0));
        assert_eq!(d.samples_per_channel(), (2, 2));
    }

    #[test]
    fn a_difference_within_the_tolerance_is_equal_and_still_measured() {
        let d = compare_sound(&[0.0, 0.5], &[0.0, 0.5 + 1.0e-5], 1, 2.0e-5);
        assert!(d.is_equal());
        // 0.5 + 1e-5 rounds in f32 to a difference of 1.0014e-5.
        assert!((d.largest - 1.0e-5).abs() < 1e-7, "{}", d.largest);
        assert!((d.largest_16bit() - 0.327_68).abs() < 1e-3, "{d}");
    }

    #[test]
    fn the_first_value_past_the_tolerance_is_named_by_sample_and_channel() {
        let ours = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let theirs = [0.0, 1.0e-6, 0.0, 0.0, 0.0, 0.5, -0.75];
        let d = compare_sound(&ours, &theirs, 2, 1.0e-5);
        assert!(!d.is_equal());
        let m = d.first_over.unwrap();
        assert_eq!((m.index, m.sample(), m.channel()), (5, 2, 1));
        assert_eq!((m.ours, m.theirs), (0.0, 0.5));
        assert_eq!(d.largest, 0.75);
        let at = d.largest_at.unwrap();
        assert_eq!((at.index, at.sample(), at.channel()), (6, 3, 0));
        assert_eq!(d.peak, 0.75);
        assert_eq!(d.largest_16bit(), 24_576.0);
        assert_eq!(
            d.to_string(),
            "3 samples a channel each, largest difference 24576.000 of a 16-bit step, \
             first past 1e-5: sample 2 of channel 1: ours 0e0, theirs 5e-1, \
             24576 apart as 16-bit at sample 3 of channel 0: ours 0e0, theirs -7.5e-1"
        );
    }

    #[test]
    fn a_streams_head_is_judged_against_its_own_tolerance() {
        // Stereo, a head of 4 samples a channel: values 0 to 7. `inside` is
        // past 2e-5 and inside 1e-4, and 1.4 steps from 0 rounds 1 apart, so
        // the 16-bit clause holds; `outside` is one step.
        let (inside, outside) = (1.4 * 2f32.powi(-15), 2f32.powi(-15));
        let ours = [0.0; 12];
        let mut theirs = [0.0; 12];
        theirs[7] = inside;
        let head = |o: &[f32], t: &[f32]| {
            let mut c = SoundCompare::new(2, 2.0e-5).with_head(4, 1.0e-4);
            c.feed(o, t);
            c.finish(o.len() as u64, t.len() as u64)
        };
        let d = head(&ours, &theirs);
        assert!(d.is_equal(), "{d}");
        assert_eq!((d.largest, d.largest_past_head), (f64::from(inside), 0.0));
        assert_eq!(d.largest_past_head_at, None);
        assert!(!compare_sound(&ours, &theirs, 2, 2.0e-5).is_equal());
        // Sample 4 of channel 0 is past the head.
        theirs[8] = outside;
        let d = head(&ours, &theirs);
        assert_eq!(d.first_over.unwrap().index, 8, "{d}");
        assert_eq!(d.largest_at.unwrap().index, 7);
        assert_eq!(d.largest_past_head, f64::from(outside));
        assert_eq!(d.largest_past_head_at.unwrap().index, 8);
        assert!(
            d.to_string()
                .ends_with("first past 2e-5: sample 4 of channel 0: ours 0e0, theirs 3.0517578e-5"),
            "{d}"
        );
        // Past the head's own tolerance, the head's tolerance is named.
        theirs[0] = 2.0e-4;
        let d = head(&ours, &theirs);
        assert_eq!(d.first_over.unwrap().index, 0);
        assert!(d.to_string().contains("first past 1e-4: sample 0"), "{d}");
        // Without a head every value takes the one tolerance.
        let d = compare_sound(&ours, &theirs, 2, 2.0e-5);
        assert_eq!((d.head, d.largest_past_head), (0, 2.0e-4f32 as f64));
    }

    #[test]
    fn the_16_bit_distance_is_each_side_rounded_by_the_pages_rule() {
        let step = 2f32.powi(-15);
        // In steps, theirs then ours: 0.49 and 1.51 round 0 and 2, though
        // 1.02 apart; 0.51 and 1.49 both round 1, 0.98 apart; ties go to
        // even (-0.5 to 0, -1.5 to -2); past full scale both clamp.
        let theirs = [0.49 * step, 0.51 * step, -0.5 * step, 1.2, 0.0, 0.0];
        let ours = [1.51 * step, 1.49 * step, -1.5 * step, 1.5, 0.0, step];
        let d = compare_sound(&ours, &theirs, 2, 1.0);
        assert_eq!((d.largest_i16, d.over_i16), (2, 2), "{d}");
        assert!(!d.is_equal(), "every float inside 1.0, two values 2 apart");
        let at = d.largest_i16_at.unwrap();
        assert_eq!((at.index, at.ours, at.theirs), (0, ours[0], theirs[0]));
        // 0.3 apart past full scale: the float tolerance sees it, 16-bit can't.
        assert_eq!(d.largest_at.unwrap().index, 3);
        // Pieces add up; within 1 counts nothing.
        let mut c = SoundCompare::new(1, 1.0);
        c.feed(&ours[1..2], &theirs[1..2]);
        c.feed(&ours[5..], &theirs[5..]);
        let d = c.finish(2, 2);
        assert_eq!((d.largest_i16, d.over_i16), (1, 0));
        assert_eq!(d.largest_i16_at.unwrap().index, 1);
        assert!(d.is_equal(), "{d}");
    }

    #[test]
    fn exactly_the_tolerance_is_within_it() {
        // Half a 16-bit step, which rounds to 0 (a tie, to even) on both sides.
        let half = 2f32.powi(-16);
        let d = compare_sound(&[0.0], &[half], 1, f64::from(half));
        assert!(d.is_equal(), "{d}");
        assert_eq!((d.largest, d.largest_i16), (f64::from(half), 0));
    }

    /// AW.71: the verdict is audio.md's pass, its 16-bit clause included
    /// (section 7's rule on both sides, every value within 1).
    #[test]
    fn the_verdict_takes_the_16_bit_clause() {
        let step = 2f32.powi(-15);
        let judge = |ours: &[f32], theirs: &[f32]| {
            let mut c = SoundCompare::new(2, 2.0e-5).with_head(4, 1.0e-4);
            c.feed(ours, theirs);
            c.finish(ours.len() as u64, theirs.len() as u64)
        };
        // At sample 3 of channel 1, inside the head's 1e-4 in float: 1.6
        // steps from 0.45 (0 against 2) fails on the 16-bit clause alone, and
        // the line names it; 1.0 step from 0.45 (0 against 1) passes.
        let theirs = [0.0f32; 8];
        let mut ours = theirs;
        ours[7] = 0.45 * step;
        let mut two = theirs;
        two[7] = 2.05 * step;
        let d = judge(&ours, &two);
        assert_eq!(
            (d.first_over, d.largest_i16, d.over_i16),
            (None, 2, 1),
            "{d}"
        );
        assert!(!d.is_equal(), "{d}");
        assert!(
            d.to_string().ends_with(&format!(
                ", 2 apart as 16-bit at sample 3 of channel 1: ours {:e}, theirs {:e}",
                ours[7], two[7]
            )),
            "{d}"
        );
        let mut one = theirs;
        one[7] = 1.45 * step;
        let d = judge(&ours, &one);
        assert_eq!((d.largest_i16, d.over_i16), (1, 0), "{d}");
        assert!(d.is_equal(), "{d}");
        assert!(!d.to_string().contains("apart as 16-bit"), "{d}");
        // Past full scale both sides clamp to 32,767: inside a loose float
        // tolerance, equal.
        let d = compare_sound(&[1.5], &[1.2], 1, 0.5);
        assert_eq!(d.largest_i16, 0);
        assert!(d.is_equal(), "{d}");
        // Every clause still binds alone: a short stream, a float past its
        // tolerance with 16-bit within 1.
        let d = compare_sound(&[0.0, 0.0], &[0.0], 1, 1.0);
        assert!(!d.is_equal());
        let d = compare_sound(&[0.0], &[0.9 * step], 1, 2.0e-5);
        assert_eq!((d.first_over.map(|m| m.index), d.largest_i16), (Some(0), 1));
        assert!(!d.is_equal());
    }

    #[test]
    fn unequal_lengths_differ_and_compare_what_both_have() {
        let d = compare_sound(&[0.1, 0.2, 0.3, 0.4], &[0.1, 0.2], 2, 0.0);
        assert!(!d.is_equal());
        assert_eq!((d.ours, d.theirs), (4, 2));
        assert_eq!(d.samples_per_channel(), (2, 1));
        assert!(d.first_over.is_none());
        assert!(
            d.to_string()
                .starts_with("ours 2 samples a channel, the reference's 1")
        );
        let d = compare_sound(&[0.1], &[0.1, 0.0], 1, 0.0);
        assert_eq!((d.ours, d.theirs), (1, 2));
        assert_eq!(d.samples_per_channel(), (1, 2), "mono: a value a sample");
    }

    #[test]
    fn the_largest_difference_is_placed_at_its_first_occurrence() {
        let d = compare_sound(
            &[0.0, 0.0, 0.5, 0.0, 0.0],
            &[0.0, -1.25, 0.25, 0.0, 0.25],
            1,
            1.0,
        );
        assert_eq!(d.largest, 1.25);
        let at = d.largest_at.unwrap();
        assert_eq!((at.index, at.ours, at.theirs), (1, 0.0, -1.25));
        assert_eq!(d.peak, 1.25, "the reference's magnitude, not ours");
        let d = compare_sound(&[2.0, 0.0], &[0.0, 0.5], 1, 9.0);
        assert_eq!((d.peak, d.largest_at.unwrap().index), (0.5, 0));
        let same = compare_sound(&[0.5, -0.5], &[0.5, -0.5], 2, 0.0);
        assert_eq!((same.largest_at, same.peak), (None, 0.5));
    }

    #[test]
    fn a_nan_is_infinitely_far() {
        let d = compare_sound(&[0.0, f32::NAN], &[0.0, 0.0], 1, 1.0);
        assert_eq!(d.largest, f64::INFINITY);
        let m = d.first_over.unwrap();
        assert_eq!((m.index, m.sample(), m.channel()), (1, 1, 0), "mono");
    }

    #[test]
    fn no_channels_is_taken_as_one() {
        let d = compare_sound(&[0.0; 6], &[0.0, 0.0, 0.0, 0.0, 0.0, 0.5], 0, 0.0);
        assert_eq!(d.samples_per_channel(), (6, 6));
        let m = d.first_over.unwrap();
        assert_eq!((m.index, m.sample(), m.channel()), (5, 5, 0));
        assert_eq!(
            d.to_string(),
            "6 samples a channel each, largest difference 16384.000 of a 16-bit step, \
             first past 0e0: sample 5 of channel 0: ours 0e0, theirs 5e-1, \
             16384 apart as 16-bit at sample 5 of channel 0: ours 0e0, theirs 5e-1"
        );
    }

    #[test]
    fn a_tolerance_is_finite_and_not_negative() {
        for (t, ok) in [
            (0.0, true),
            (2.0e-5, true),
            (f64::NAN, false),
            (-1.0, false),
            (f64::INFINITY, false),
        ] {
            assert_eq!(tolerance_ok(t), ok, "{t}");
        }
    }

    #[test]
    #[should_panic(expected = "the sound tolerance is NaN")]
    fn a_nan_tolerance_is_a_harness_bug() {
        SoundCompare::new(1, f64::NAN);
    }

    #[test]
    #[should_panic(expected = "the head's sound tolerance is NaN")]
    fn a_nan_head_tolerance_is_a_harness_bug() {
        let _ = SoundCompare::new(1, 0.0).with_head(4, f64::NAN);
    }

    #[test]
    #[should_panic(expected = "the head's sound tolerance is -1")]
    fn a_negative_head_tolerance_is_a_harness_bug() {
        let _ = SoundCompare::new(1, 0.0).with_head(4, -1.0);
    }

    #[test]
    #[should_panic(expected = "the sound tolerance is -1")]
    fn a_negative_tolerance_is_a_harness_bug() {
        SoundCompare::new(1, -1.0);
    }

    #[test]
    #[should_panic(expected = "the sound tolerance is inf")]
    fn an_infinite_tolerance_is_a_harness_bug() {
        SoundCompare::new(1, f64::INFINITY);
    }

    #[test]
    fn pieces_keep_their_place_in_the_stream() {
        let mut c = SoundCompare::new(2, 0.0);
        c.feed(&[0.0; 4], &[0.0; 4]);
        assert!(c.first_over().is_none());
        c.feed(&[0.0, 0.0, 0.0], &[0.0, 0.0, 0.25]);
        assert_eq!(c.largest(), 0.25);
        c.feed(&[0.0], &[1.0]);
        assert_eq!(c.compared(), 8);
        let m = *c.first_over().unwrap();
        assert_eq!((m.index, m.sample(), m.channel()), (6, 3, 0));
        let d = c.finish(8, 8);
        assert_eq!(d.largest, 1.0);
        assert_eq!(d.largest_at.unwrap().index, 7, "placed across pieces");
        assert_eq!(d.first_over.unwrap().index, 6, "the first stays first");
    }

    #[test]
    #[should_panic(expected = "unequal length")]
    fn pieces_of_unequal_length_are_a_harness_bug() {
        SoundCompare::new(1, 0.0).feed(&[0.0], &[]);
    }
}
