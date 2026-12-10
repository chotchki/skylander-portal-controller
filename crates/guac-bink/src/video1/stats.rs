//! What a decode met, counted for the facts video1.md leaves `OPEN:` (how
//! often each block code occurs, motion sources, scaled blocks at the edge of
//! an odd grid, the one-for-all refills). Test builds only: the counters are
//! compiled out of a build without `test-fixtures`, and off until a test
//! turns them on ([`super::Decoder::count_into`]).

use std::fmt;

use super::coder::MapKind;
use super::plane::{BUNDLE_NAMES, BUNDLES};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub frames: u64,
    pub planes: u64,
    /// Decoded blocks by code; a scaled block counts once, at its top-left.
    pub blocks: [u64; 16],
    /// Type-1 entries passed over: the lower halves of scaled blocks, on odd
    /// rows.
    pub scaled_lower_halves: u64,
    /// Type-1 entries at an odd column of an even row, passed over the same
    /// way; a valid stream has none.
    pub scaled_stray: u64,
    /// Scaled blocks by sub-type code (0 to 15, valid ones 3, 5, 6, 8, 9).
    pub subtypes: [u64; 16],
    /// Scaled blocks at the last column of an odd-width grid.
    pub scaled_at_right_edge: u64,
    /// Scaled blocks on the last row of an odd-height grid.
    pub scaled_at_bottom_edge: u64,
    /// Motion sources checked (motion, residue and inter blocks); one
    /// outside the grid fails the frame, so it is never counted as passed.
    pub motion_sources: u64,
    /// Refills that read a non-zero count, by bundle.
    pub refills: [u64; BUNDLES],
    /// Of those, the ones that took the one-for-all path.
    pub one_for_all: [u64; BUNDLES],
    /// Coders by how their map was coded.
    pub coders_table0: u64,
    pub coders_head: u64,
    /// Interleave coders by passes (1 to 4).
    pub coders_passes: [u64; 4],
    /// Planes that ended with values still queued in a bundle.
    pub planes_with_leftovers: u64,
    /// Frames whose lead word isn't the byte where the luma plane ends.
    pub lead_word_mismatches: u64,
    /// Frames whose third plane's alignment didn't land on the packet's end.
    pub packets_not_ending_at_the_third_plane: u64,
    /// Inter (ADD rule) pixels whose sum left 0..255 and wrapped.
    pub add_wraps: u64,
    /// Intra IDCT outputs (PUT rule) outside 0..255.
    pub put_wraps: u64,
    /// Residue values past 127 in magnitude (where RAD's DLL and FFmpeg
    /// part ways, video1.md, The residue coder).
    pub residue_past_127: u64,
}

impl Stats {
    pub fn coder(&mut self, kind: MapKind) {
        match kind {
            MapKind::Table0 => self.coders_table0 += 1,
            MapKind::Head(_) => self.coders_head += 1,
            MapKind::Passes(n) => self.coders_passes[usize::from(n - 1)] += 1,
        }
    }

    pub fn block(&mut self, t: i16) {
        self.blocks[t as usize & 15] += 1;
    }

    pub fn scaled_entry_skipped(&mut self, even_row: bool) {
        if even_row {
            self.scaled_stray += 1;
        } else {
            self.scaled_lower_halves += 1;
        }
    }

    pub fn subtype(&mut self, s: i16) {
        self.subtypes[s as usize & 15] += 1;
    }

    pub fn edge_scaled(&mut self, right: bool, bottom: bool) {
        self.scaled_at_right_edge += u64::from(right);
        self.scaled_at_bottom_edge += u64::from(bottom);
    }

    pub fn refill(&mut self, b: usize, one_for_all: bool) {
        self.refills[b] += 1;
        self.one_for_all[b] += u64::from(one_for_all);
    }

    pub fn plane_end(&mut self, leftovers: bool) {
        self.planes += 1;
        self.planes_with_leftovers += u64::from(leftovers);
    }

    pub fn add_wrap(&mut self, sum: i32) {
        self.add_wraps += u64::from(!(0..=255).contains(&sum));
    }

    pub fn put_wrap(&mut self, y: &[i32; 64]) {
        self.put_wraps += y.iter().filter(|v| !(0..=255).contains(*v)).count() as u64;
    }

    pub fn residue(&mut self, r: &[i32; 64]) {
        self.residue_past_127 += r.iter().filter(|v| v.abs() > 127).count() as u64;
    }

    /// Merges another decoder's counts (a disc run sums one a file); a new
    /// counter needs its line here.
    pub fn add(&mut self, other: &Stats) {
        let sum = |a: &mut [u64], b: &[u64]| a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        self.frames += other.frames;
        self.planes += other.planes;
        sum(&mut self.blocks, &other.blocks);
        self.scaled_lower_halves += other.scaled_lower_halves;
        self.scaled_stray += other.scaled_stray;
        sum(&mut self.subtypes, &other.subtypes);
        self.scaled_at_right_edge += other.scaled_at_right_edge;
        self.scaled_at_bottom_edge += other.scaled_at_bottom_edge;
        self.motion_sources += other.motion_sources;
        sum(&mut self.refills, &other.refills);
        sum(&mut self.one_for_all, &other.one_for_all);
        self.coders_table0 += other.coders_table0;
        self.coders_head += other.coders_head;
        sum(&mut self.coders_passes, &other.coders_passes);
        self.planes_with_leftovers += other.planes_with_leftovers;
        self.lead_word_mismatches += other.lead_word_mismatches;
        self.packets_not_ending_at_the_third_plane += other.packets_not_ending_at_the_third_plane;
        self.add_wraps += other.add_wraps;
        self.put_wraps += other.put_wraps;
        self.residue_past_127 += other.residue_past_127;
    }
}

const BLOCK_NAMES: [&str; 10] = [
    "skip", "scaled", "motion", "run", "residue", "intra", "fill", "inter", "pattern", "raw",
];

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "frames {}, planes {}", self.frames, self.planes)?;
        write!(f, "blocks:")?;
        for (name, n) in BLOCK_NAMES.iter().zip(&self.blocks) {
            write!(f, " {name} {n}")?;
        }
        writeln!(f, "; codes 10-15 {}", self.blocks[10..].iter().sum::<u64>())?;
        write!(f, "scaled sub-types:")?;
        for (name, n) in BLOCK_NAMES.iter().zip(&self.subtypes) {
            if *n > 0 || matches!(*name, "run" | "intra" | "fill" | "pattern" | "raw") {
                write!(f, " {name} {n}")?;
            }
        }
        writeln!(
            f,
            "; scaled lower halves {}, stray type-1 at an odd column {}",
            self.scaled_lower_halves, self.scaled_stray
        )?;
        writeln!(
            f,
            "scaled at the right edge of an odd grid {}, at the bottom edge {}",
            self.scaled_at_right_edge, self.scaled_at_bottom_edge
        )?;
        writeln!(f, "motion sources inside the grid {}", self.motion_sources)?;
        write!(f, "refills (one for all):")?;
        for (b, name) in BUNDLE_NAMES.iter().enumerate() {
            let name = name.trim_end_matches(" bundle");
            write!(f, " {name} {} ({})", self.refills[b], self.one_for_all[b])?;
        }
        writeln!(f)?;
        writeln!(
            f,
            "coders: table 0 {}, head {}, passes 1/2/3/4 {}/{}/{}/{}",
            self.coders_table0,
            self.coders_head,
            self.coders_passes[0],
            self.coders_passes[1],
            self.coders_passes[2],
            self.coders_passes[3]
        )?;
        writeln!(
            f,
            "planes with values left queued {}; lead words off {}; packets not ending at the third plane {}",
            self.planes_with_leftovers,
            self.lead_word_mismatches,
            self.packets_not_ending_at_the_third_plane
        )?;
        write!(
            f,
            "ADD-rule wraps {}, PUT-rule wraps {}, residue values past 127 {}",
            self.add_wraps, self.put_wraps, self.residue_past_127
        )
    }
}
