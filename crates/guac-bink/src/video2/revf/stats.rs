//! What a revision `f` decode met, counted so the disc walk can re-measure
//! the page facts video2f.md states from its own parser and probes (2.1, 5.4,
//! 5.8, 7.1, F1, F12): the frame flag words, the quantisers a plane, the
//! macroblock types, vectors the edge rule moves, DC-only quadrants and 5.8's
//! two rounding exceptions, slice starts with `b >= 10`, slice offset words
//! and frame ends, smoother sums where 7.1's `half` parts from 0.5. Test
//! builds only: compiled out without `test-fixtures` and off until a test
//! turns them on ([`super::Decoder::count_into`]).

use std::fmt;

use super::super::decode::FrameBits;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub keyframes: u64,
    /// Frame flag words and how many frames carried each, by word.
    pub flag_words: Vec<(u32, u64)>,
    /// Coded planes by (plane, kind) pair (Y, C1, C2 intra, then residual)
    /// and quantiser.
    pub quantisers: [[u64; 16]; 6],
    /// Macroblocks by type: INTRA (every keyframe macroblock), SKIP, MOTION,
    /// RESIDUAL.
    pub mb_types: [u64; 4],
    /// Vector components 13.4's `g` rule moved, x and y: the vectors that
    /// left the picture.
    pub vectors_moved: [u64; 2],
    /// Residual quadrants by 5.8's path: some block read a non-zero AC level
    /// (the transform), or none did (each block adds its rounded DC).
    pub ac_quadrants: u64,
    pub dc_only_quadrants: u64,
    /// Blocks of DC-only quadrants by their DC: exactly 4, exactly 12 (5.8's
    /// two exceptions), and 20 and -12, the next places `dc/8 + 1/2` is a
    /// whole number.
    pub dc_only_4: u64,
    pub dc_only_12: u64,
    pub dc_only_20: u64,
    pub dc_only_minus_12: u64,
    /// Coded blocks (CBP bit set) whose levels were all coded zeros.
    pub zero_level_blocks: u64,
    /// Intra planes of a slice's first macroblock, and those with `b >= 10`.
    pub slice_first_planes: u64,
    pub slice_first_from_zero: u64,
    /// Two-slice frames whose second slice didn't start at its offset word.
    pub offset_word_mismatches: u64,
    /// Frames whose macroblocks ended 32 or more bits before the packet's end.
    pub loose_ends: u64,
    /// Smoothed samples whose float32 sum (7.1) is 0.49999997, 0.5 or 1.5:
    /// the three sums where `floor(acc + half)` gives one level under
    /// `floor(acc + 0.5)`.
    pub smooth_low_sums: [u64; 3],
}

/// The three float32 sums of [`Stats::smooth_low_sums`], by bit pattern.
pub const SMOOTH_LOW_SUMS: [u32; 3] = [0x3eff_ffff, 0x3f00_0000, 0x3fc0_0000];

/// Which of [`SMOOTH_LOW_SUMS`] a smoothed sample's float32 sum is, if any.
#[inline]
pub(super) fn low_sum(acc: f32) -> Option<usize> {
    SMOOTH_LOW_SUMS.iter().position(|&b| b == acc.to_bits())
}

impl Stats {
    pub(super) fn frame(
        &mut self,
        flags: u32,
        keyframe: bool,
        offset_word: u32,
        bits: &FrameBits,
        len: usize,
    ) {
        self.frames += 1;
        self.keyframes += u64::from(keyframe);
        match self.flag_words.binary_search_by_key(&flags, |w| w.0) {
            Ok(i) => self.flag_words[i].1 += 1,
            Err(i) => self.flag_words.insert(i, (flags, 1)),
        }
        if let Some(&start) = bits.slice_starts.get(1) {
            self.offset_word_mismatches += u64::from(start != 8 * u64::from(offset_word));
        }
        self.loose_ends += u64::from(8 * len as u64 - bits.end >= 32);
    }

    pub(super) fn slice_start(&mut self, from_zero: bool) {
        self.slice_first_planes += 1;
        self.slice_first_from_zero += u64::from(from_zero);
    }

    pub(super) fn quadrant(&mut self, with_ac: bool, dcs: impl Iterator<Item = i32>) {
        if with_ac {
            self.ac_quadrants += 1;
            return;
        }
        self.dc_only_quadrants += 1;
        for dc in dcs {
            match dc {
                4 => self.dc_only_4 += 1,
                12 => self.dc_only_12 += 1,
                20 => self.dc_only_20 += 1,
                -12 => self.dc_only_minus_12 += 1,
                _ => {}
            }
        }
    }

    /// Merges another decoder's counts (a disc run sums one a file); a new
    /// counter needs its line here.
    pub fn add(&mut self, other: &Stats) {
        let sum = |a: &mut [u64], b: &[u64]| a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        self.frames += other.frames;
        self.keyframes += other.keyframes;
        for &(w, n) in &other.flag_words {
            match self.flag_words.binary_search_by_key(&w, |e| e.0) {
                Ok(i) => self.flag_words[i].1 += n,
                Err(i) => self.flag_words.insert(i, (w, n)),
            }
        }
        for (a, b) in self.quantisers.iter_mut().zip(&other.quantisers) {
            sum(a, b);
        }
        sum(&mut self.mb_types, &other.mb_types);
        sum(&mut self.vectors_moved, &other.vectors_moved);
        self.ac_quadrants += other.ac_quadrants;
        self.dc_only_quadrants += other.dc_only_quadrants;
        self.dc_only_4 += other.dc_only_4;
        self.dc_only_12 += other.dc_only_12;
        self.dc_only_20 += other.dc_only_20;
        self.dc_only_minus_12 += other.dc_only_minus_12;
        self.zero_level_blocks += other.zero_level_blocks;
        self.slice_first_planes += other.slice_first_planes;
        self.slice_first_from_zero += other.slice_first_from_zero;
        self.offset_word_mismatches += other.offset_word_mismatches;
        self.loose_ends += other.loose_ends;
        sum(&mut self.smooth_low_sums, &other.smooth_low_sums);
    }
}

const PAIRS: [&str; 6] = ["Y", "C1", "C2", "residual Y", "residual C1", "residual C2"];
const TYPES: [&str; 4] = ["intra", "skip", "motion", "residual"];

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "frames {}, keyframes {}", self.frames, self.keyframes)?;
        write!(f, "frame flag words:")?;
        for (w, n) in &self.flag_words {
            write!(f, " {w:#x} {n}")?;
        }
        writeln!(f)?;
        for (name, qs) in PAIRS.iter().zip(&self.quantisers) {
            write!(f, "quantisers {name}:")?;
            for (q, n) in qs.iter().enumerate().filter(|(_, n)| **n > 0) {
                write!(f, " {q}:{n}")?;
            }
            writeln!(f)?;
        }
        write!(f, "macroblocks:")?;
        for (name, n) in TYPES.iter().zip(&self.mb_types) {
            write!(f, " {name} {n}")?;
        }
        writeln!(f)?;
        writeln!(
            f,
            "vector components moved by 13.4's rule: x {}, y {}",
            self.vectors_moved[0], self.vectors_moved[1]
        )?;
        writeln!(
            f,
            "residual quadrants: with AC {}, DC-only {}; DC-only blocks at dc 4 {}, 12 {}, 20 {}, \
             -12 {}",
            self.ac_quadrants,
            self.dc_only_quadrants,
            self.dc_only_4,
            self.dc_only_12,
            self.dc_only_20,
            self.dc_only_minus_12
        )?;
        writeln!(
            f,
            "coded blocks with only zero levels: {}",
            self.zero_level_blocks
        )?;
        writeln!(
            f,
            "slice-first intra planes {}, with b >= 10 {}",
            self.slice_first_planes, self.slice_first_from_zero
        )?;
        writeln!(
            f,
            "second slices off their offset word {}, frames ending 32 or more bits early {}",
            self.offset_word_mismatches, self.loose_ends
        )?;
        let [a, b, c] = self.smooth_low_sums;
        write!(
            f,
            "smoothed samples whose float32 sum is 0.49999997 {a}, 0.5 {b}, 1.5 {c}"
        )
    }
}
