//! Bink 1 video packets built in code (design decision 8), from video1.md's
//! syntax: a plane header of coders, the bundles refilled at each block row,
//! and every block code with what it reads from the stream. It makes no
//! attempt at compression; it writes what a test describes, including
//! streams that are wrong on purpose.
//!
//! [`packet`] writes a whole video packet from a [`Picture`]'s three
//! [`PlaneSpec`]s; [`PlaneWriter`] writes the pieces of one plane for a test
//! that needs a stream no spec describes; [`movie`] lays packets out as a
//! whole file with the container writer. The coefficient and residue coders
//! here are encoders of their own, written from the page's pseudocode apart
//! from the decoder's.

use crate::bits::BitWriter;
use crate::error::Family;
use crate::fixtures::{FrameSpec, Movie};

use super::plane::{
    BUNDLES, COLOURS, Geom, INTER_DC, INTRA_DC, MOVE_X, MOVE_Y, PATTERNS, RUNS, SUBTYPES, TYPES,
};
use super::tables::{COEF_SCAN, TREE_CODES, TREE_LENGTHS, TYPE_REPEAT_LENGTHS};

/// A coder as the plane header writes it (video1.md, Reading a coder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoderSpec {
    /// Code table 0: raw nibbles, the map 0..15.
    Table0,
    /// Code table `table` (1 to 15) with an explicit head of 1 to 8 values.
    Head { table: u8, head: Vec<u8> },
    /// Code table `table` (1 to 15) with 1 to 4 interleave passes, `bits`
    /// read in order by the merges (zeros once they run out).
    Passes {
        table: u8,
        passes: u8,
        bits: Vec<bool>,
    },
}

impl CoderSpec {
    /// The map the reader builds from this spec, worked out here apart from
    /// the reader's code.
    pub fn map(&self) -> [u8; 16] {
        let identity: [u8; 16] = std::array::from_fn(|i| i as u8);
        match self {
            CoderSpec::Table0 => identity,
            CoderSpec::Head { head, .. } => {
                let mut v: Vec<u8> = head.clone();
                v.extend((0..16).filter(|x| !head.contains(x)));
                v.truncate(16);
                v.try_into().expect("16 entries")
            }
            CoderSpec::Passes { passes, bits, .. } => {
                let mut map = identity.to_vec();
                let mut bits = bits.iter().copied();
                let mut w = 1;
                for _ in 0..*passes {
                    let mut next = Vec::with_capacity(16);
                    for group in map.chunks(2 * w) {
                        let (mut a, mut b) = (group[..w].iter(), group[w..].iter());
                        let (mut na, mut nb) = (a.next(), b.next());
                        while let (Some(&x), Some(&y)) = (na, nb) {
                            if bits.next().unwrap_or(false) {
                                next.push(y);
                                nb = b.next();
                            } else {
                                next.push(x);
                                na = a.next();
                            }
                        }
                        next.extend(na.into_iter().chain(a));
                        next.extend(nb.into_iter().chain(b));
                    }
                    map = next;
                    w *= 2;
                }
                map.try_into().expect("16 entries")
            }
        }
    }

    fn table(&self) -> u8 {
        match self {
            CoderSpec::Table0 => 0,
            CoderSpec::Head { table, .. } | CoderSpec::Passes { table, .. } => *table,
        }
    }

    fn write(&self, w: &mut BitWriter) {
        match self {
            CoderSpec::Table0 => w.put(4, 0),
            CoderSpec::Head { table, head } => {
                assert!(*table != 0 && (1..=8).contains(&head.len()), "{self:?}");
                w.put(4, u32::from(*table));
                w.put_bit(true);
                w.put(3, head.len() as u32 - 1);
                for &v in head {
                    w.put(4, u32::from(v));
                }
            }
            CoderSpec::Passes {
                table,
                passes,
                bits,
            } => {
                assert!(*table != 0 && (1..=4).contains(passes), "{self:?}");
                w.put(4, u32::from(*table));
                w.put_bit(false);
                w.put(2, u32::from(passes - 1));
                for i in 0..merge_bits(*passes, bits) {
                    w.put_bit(bits.get(i).copied().unwrap_or(false));
                }
            }
        }
    }
}

/// How many bits the interleave passes read, given these bits (zeros after):
/// one an output entry while both runs of a merge have entries left.
fn merge_bits(passes: u8, bits: &[bool]) -> usize {
    let mut taken = 0;
    let mut w = 1;
    for _ in 0..passes {
        for _ in 0..16 / (2 * w) {
            let (mut a, mut b) = (w, w);
            while a > 0 && b > 0 {
                if bits.get(taken).copied().unwrap_or(false) {
                    b -= 1;
                } else {
                    a -= 1;
                }
                taken += 1;
            }
        }
        w *= 2;
    }
    taken
}

// The 23 coders of a plane header, in reading order: TYPES, SUBTYPES,
// COLOUR_HIGH[0..15], COLOUR_LOW, PATTERN, MOVE_X, MOVE_Y, RUN.
pub const CODER_TYPES: usize = 0;
pub const CODER_SUBTYPES: usize = 1;
pub const CODER_COLOUR_HIGH: usize = 2;
pub const CODER_COLOUR_LOW: usize = 18;
pub const CODER_PATTERN: usize = 19;
pub const CODER_MOVE_X: usize = 20;
pub const CODER_MOVE_Y: usize = 21;
pub const CODER_RUN: usize = 22;

/// A block's DC and AC coefficients, for intra, inter and scaled intra
/// blocks. `coefficients` are at NATURAL positions; index 0 is ignored (the
/// DC comes from its bundle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dct {
    pub dc: i16,
    pub coefficients: [i32; 64],
    pub quantiser: u8,
}

impl Dct {
    /// A DC alone.
    pub fn dc(dc: i16, quantiser: u8) -> Dct {
        Dct {
            dc,
            coefficients: [0; 64],
            quantiser,
        }
    }
}

/// One run of a run block (video1.md, Type 3, run).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Run {
    /// `len` (1 to 16) positions of one colour: bit 1.
    Same { len: u8, colour: u8 },
    /// A colour a position, 1 to 16 of them: bit 0.
    Each(Vec<u8>),
}

impl Run {
    fn len(&self) -> usize {
        match self {
            Run::Same { len, .. } => usize::from(*len),
            Run::Each(c) => c.len(),
        }
    }
}

/// A run block: a scan choice, its runs, and the 64th colour when the runs
/// end at 63.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunBlock {
    pub scan: u8,
    pub runs: Vec<Run>,
    pub last: Option<u8>,
}

/// A residue: the start mask's log2 (0 to 7), the 7-bit budget, and the
/// values aimed for at NATURAL positions, magnitudes under `2 << start`. The
/// writer codes each magnitude's bits and its sign as the page's walk reads
/// them, stopping where the budget does. A value past 127 doesn't decode to
/// itself: the decoder keeps signed bytes (video1.md, The residue coder), and
/// [`residue_stream`] answers what it ends with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Residue {
    pub start: u8,
    pub budget: u8,
    pub values: [i16; 64],
}

/// A scaled block's 8×8 tile, by sub-type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tile {
    Run(RunBlock),
    Intra(Dct),
    Fill(u8),
    Pattern {
        colours: [u8; 2],
        rows: [u8; 8],
    },
    Raw([u8; 64]),
    /// Any other sub-type code, with nothing after it.
    Code(u8),
}

/// One TYPES entry and what follows it (video1.md, Blocks).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Skip,
    /// Type 1 on an even row at an even column: the tile, doubled.
    Scaled(Tile),
    /// A type-1 entry with nothing after it: the lower half on the odd row
    /// below a scaled block, which steps two columns, or, anywhere else, a
    /// stray the decoder refuses (video1.md, Blocks).
    ScaledLower,
    Motion {
        mx: i8,
        my: i8,
    },
    Run(RunBlock),
    Residue {
        mx: i8,
        my: i8,
        residue: Residue,
    },
    Intra(Dct),
    Fill(u8),
    Inter {
        mx: i8,
        my: i8,
        dct: Dct,
    },
    Pattern {
        colours: [u8; 2],
        rows: [u8; 8],
    },
    Raw([u8; 64]),
    /// Any other type code, with nothing after it.
    Code(u8),
}

impl Block {
    /// The TYPES value the entry is written as.
    pub fn code(&self) -> u8 {
        match self {
            Block::Skip => 0,
            Block::Scaled(_) | Block::ScaledLower => 1,
            Block::Motion { .. } => 2,
            Block::Run(_) => 3,
            Block::Residue { .. } => 4,
            Block::Intra(_) => 5,
            Block::Fill(_) => 6,
            Block::Inter { .. } => 7,
            Block::Pattern { .. } => 8,
            Block::Raw(_) => 9,
            Block::Code(c) => *c,
        }
    }
}

/// How a refill's values are coded where the page offers a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Coding {
    /// A value at a time (for TYPES and SUBTYPES, literals only).
    #[default]
    Plain,
    /// The one-for-all bit, where the bundle has one and every value of the
    /// refill is equal; plain otherwise.
    OneForAll,
    /// TYPES and SUBTYPES: runs of the last literal as repeat symbols 12 to
    /// 15 (32, 12, 8, 4, greedily); plain for the other bundles.
    Repeats,
}

/// How far ahead a refill sends values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Refill {
    /// One block row's values a refill (a row needing none waits for the
    /// next row that does).
    #[default]
    PerRow,
    /// As many whole rows as the count field holds.
    Ahead,
}

/// One plane: its coders, its block rows, and how its bundles are coded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaneSpec {
    pub coders: Vec<CoderSpec>,
    pub rows: Vec<Vec<Block>>,
    pub coding: [Coding; BUNDLES],
    pub refill: Refill,
}

impl PlaneSpec {
    /// Rows of entries as given, table 0 for every coder, plain per-row
    /// refills.
    pub fn new(rows: Vec<Vec<Block>>) -> PlaneSpec {
        PlaneSpec {
            coders: vec![CoderSpec::Table0; 23],
            rows,
            coding: [Coding::Plain; BUNDLES],
            refill: Refill::PerRow,
        }
    }

    /// `bh` rows of `bw` one-column blocks from `f(bx, by)`.
    pub fn grid(bw: usize, bh: usize, f: impl Fn(usize, usize) -> Block) -> PlaneSpec {
        PlaneSpec::new(
            (0..bh)
                .map(|by| (0..bw).map(|bx| f(bx, by)).collect())
                .collect(),
        )
    }

    /// One coding for all nine bundles; a bundle without the choice codes
    /// plainly.
    pub fn coded(mut self, coding: Coding) -> PlaneSpec {
        self.coding = [coding; BUNDLES];
        self
    }

    pub fn refill(mut self, refill: Refill) -> PlaneSpec {
        self.refill = refill;
        self
    }

    /// Coder `which` (a `CODER_*` index) as `spec`.
    pub fn coder(mut self, which: usize, spec: CoderSpec) -> PlaneSpec {
        self.coders[which] = spec;
        self
    }
}

/// The values one row takes from each bundle, in take order.
#[derive(Default)]
struct Takes {
    bundles: [Vec<i16>; BUNDLES],
}

impl Takes {
    fn colours(&mut self, cs: &[u8]) {
        self.bundles[COLOURS].extend(cs.iter().map(|&c| i16::from(c)));
    }

    fn run(&mut self, rb: &RunBlock) {
        for run in &rb.runs {
            self.bundles[RUNS].push(run.len() as i16 - 1);
            match run {
                Run::Same { colour, .. } => self.colours(&[*colour]),
                Run::Each(cs) => self.colours(cs),
            }
        }
        if let Some(c) = rb.last {
            self.colours(&[c]);
        }
    }

    fn pattern(&mut self, colours: &[u8; 2], rows: &[u8; 8]) {
        self.colours(colours);
        self.bundles[PATTERNS].extend(rows.iter().map(|&m| i16::from(m)));
    }

    fn motion(&mut self, mx: i8, my: i8) {
        self.bundles[MOVE_X].push(i16::from(mx));
        self.bundles[MOVE_Y].push(i16::from(my));
    }

    fn tile(&mut self, t: &Tile) {
        match t {
            Tile::Run(rb) => self.run(rb),
            Tile::Intra(d) => self.bundles[INTRA_DC].push(d.dc),
            Tile::Fill(c) => self.colours(&[*c]),
            Tile::Pattern { colours, rows } => self.pattern(colours, rows),
            Tile::Raw(px) => self.colours(px),
            Tile::Code(_) => {}
        }
    }

    fn block(&mut self, b: &Block) {
        self.bundles[TYPES].push(i16::from(b.code()));
        match b {
            Block::Scaled(t) => {
                let s = match t {
                    Tile::Run(_) => 3,
                    Tile::Intra(_) => 5,
                    Tile::Fill(_) => 6,
                    Tile::Pattern { .. } => 8,
                    Tile::Raw(_) => 9,
                    Tile::Code(c) => *c,
                };
                self.bundles[SUBTYPES].push(i16::from(s));
                self.tile(t);
            }
            Block::Motion { mx, my } | Block::Residue { mx, my, .. } => self.motion(*mx, *my),
            Block::Run(rb) => self.run(rb),
            Block::Intra(d) => self.bundles[INTRA_DC].push(d.dc),
            Block::Fill(c) => self.colours(&[*c]),
            Block::Inter { mx, my, dct } => {
                self.motion(*mx, *my);
                self.bundles[INTER_DC].push(dct.dc);
            }
            Block::Pattern { colours, rows } => self.pattern(colours, rows),
            Block::Raw(px) => self.colours(px),
            Block::Skip | Block::ScaledLower | Block::Code(_) => {}
        }
    }
}

/// Writes one plane's pieces into a packet being built.
pub struct PlaneWriter<'w> {
    w: &'w mut BitWriter,
    geom: Geom,
    coders: Vec<CoderSpec>,
    maps: Vec<[u8; 16]>,
    colour_context: u8,
}

impl<'w> PlaneWriter<'w> {
    /// A plane of the `bw` by `bh` grid whose count fields use the width
    /// `wc` (luma: the picture's width; chroma: half of it).
    pub fn new(w: &'w mut BitWriter, wc: usize, bw: usize, bh: usize) -> Self {
        PlaneWriter {
            w,
            geom: Geom::new(wc, bw, bh),
            coders: vec![CoderSpec::Table0; 23],
            maps: vec![CoderSpec::Table0.map(); 23],
            colour_context: 0,
        }
    }

    /// The writer, for bits a test adds by hand between the pieces.
    pub fn bits(&mut self) -> &mut BitWriter {
        self.w
    }

    /// The count-field width of bundle `b`, from the plane's grid and its
    /// width for count fields.
    pub fn count_width(&self, b: usize) -> u32 {
        self.geom.widths[b]
    }

    /// The plane header: 23 coders. The colour context starts over.
    pub fn coders(&mut self, coders: &[CoderSpec]) {
        assert_eq!(coders.len(), 23, "a plane has 23 coders");
        for c in coders {
            c.write(self.w);
        }
        self.coders = coders.to_vec();
        self.maps = coders.iter().map(CoderSpec::map).collect();
        self.colour_context = 0;
    }

    /// `value` through coder `which`: the codeword of the first leaf its
    /// map sends to `value`.
    pub fn sym(&mut self, which: usize, value: u8) {
        let coder = &self.coders[which];
        let leaf = self.maps[which]
            .iter()
            .position(|&v| v == value)
            .unwrap_or_else(|| panic!("no leaf of {coder:?} maps to {value}"));
        let t = usize::from(coder.table());
        self.w.put(
            u32::from(TREE_LENGTHS[t][leaf]),
            u32::from(TREE_CODES[t][leaf]),
        );
    }

    /// A refill's count field alone: 0 closes the bundle.
    pub fn count(&mut self, b: usize, count: usize) {
        let width = self.geom.widths[b];
        assert!(count < 1 << width, "{count} values in a {width}-bit count");
        self.w.put(width, count as u32);
    }

    /// A refill of bundle `b` with `values`, its count field first.
    pub fn refill(&mut self, b: usize, values: &[i16], coding: Coding) {
        self.count(b, values.len());
        if !values.is_empty() {
            self.values(b, values, coding);
        }
    }

    /// A refill's values after its count (video1.md, each bundle's coding).
    pub fn values(&mut self, b: usize, values: &[i16], coding: Coding) {
        let one = coding == Coding::OneForAll && values.iter().all(|&v| v == values[0]);
        let list: &[i16] = if one { &values[..1] } else { values };
        match b {
            TYPES | SUBTYPES => {
                let coder = if b == TYPES {
                    CODER_TYPES
                } else {
                    CODER_SUBTYPES
                };
                self.w.put_bit(one);
                if one {
                    // raw, not through the map
                    self.w.put(4, values[0] as u32);
                    return;
                }
                let mut last = 0i16;
                let mut i = 0;
                while i < values.len() {
                    let run = values[i..].iter().take_while(|&&x| x == last).count();
                    let repeat = (0..4)
                        .rev()
                        .find(|&s| usize::from(TYPE_REPEAT_LENGTHS[s]) <= run);
                    if let (Coding::Repeats, Some(s)) = (coding, repeat) {
                        self.sym(coder, 12 + s as u8);
                        i += usize::from(TYPE_REPEAT_LENGTHS[s]);
                        continue;
                    }
                    let v = values[i];
                    assert!((0..12).contains(&v), "the literal type {v} has no symbol");
                    self.sym(coder, v as u8);
                    last = v;
                    i += 1;
                }
            }
            COLOURS => {
                self.w.put_bit(one);
                for &c in list {
                    let (high, low) = ((c as u8) >> 4, (c as u8) & 15);
                    self.sym(CODER_COLOUR_HIGH + usize::from(self.colour_context), high);
                    self.colour_context = high;
                    self.sym(CODER_COLOUR_LOW, low);
                }
            }
            PATTERNS => {
                for &m in values {
                    self.sym(CODER_PATTERN, (m as u8) & 15);
                    self.sym(CODER_PATTERN, (m as u8) >> 4);
                }
            }
            MOVE_X | MOVE_Y => {
                let coder = if b == MOVE_X {
                    CODER_MOVE_X
                } else {
                    CODER_MOVE_Y
                };
                self.w.put_bit(one);
                for &v in list {
                    let m = v.unsigned_abs() as u8;
                    assert!(m < 16, "a motion of {v}");
                    if one {
                        self.w.put(4, u32::from(m));
                    } else {
                        self.sym(coder, m);
                    }
                    if m != 0 {
                        self.w.put_bit(v < 0);
                    }
                }
            }
            INTRA_DC | INTER_DC => self.dc(b == INTRA_DC, values),
            _ => {
                self.w.put_bit(one);
                if one {
                    self.w.put(4, values[0] as u32);
                } else {
                    for &v in values {
                        self.sym(CODER_RUN, v as u8);
                    }
                }
            }
        }
    }

    /// DC values: the first raw, then groups of up to 8 deltas, each group
    /// with the narrowest width its deltas fit.
    fn dc(&mut self, intra: bool, values: &[i16]) {
        let first = values[0];
        if intra {
            assert!((0..2048).contains(&first), "an intra DC of {first}");
            self.w.put(11, first as u32);
        } else {
            assert!(first.unsigned_abs() < 1024, "an inter DC of {first}");
            self.w.put(10, u32::from(first.unsigned_abs()));
            if first != 0 {
                self.w.put_bit(first < 0);
            }
        }
        let deltas: Vec<i32> = values
            .windows(2)
            .map(|p| i32::from(p[1]) - i32::from(p[0]))
            .collect();
        for group in deltas.chunks(8) {
            let widest = group.iter().map(|d| d.unsigned_abs()).max().unwrap_or(0);
            let width = 32 - widest.leading_zeros();
            assert!(width < 16, "a delta of {widest} needs {width} bits");
            self.w.put(4, width);
            if width == 0 {
                continue;
            }
            for &d in group {
                self.w.put(width, d.unsigned_abs());
                if d != 0 {
                    self.w.put_bit(d < 0);
                }
            }
        }
    }

    /// What one block reads from the stream itself, after its bundles
    /// (video1.md, the blocks table's last column).
    pub fn block_stream(&mut self, b: &Block) {
        match b {
            Block::Scaled(Tile::Run(rb)) | Block::Run(rb) => run_stream(self.w, rb),
            Block::Scaled(Tile::Intra(d)) | Block::Intra(d) | Block::Inter { dct: d, .. } => {
                dct_stream(self.w, d)
            }
            Block::Residue { residue, .. } => {
                self.w.put(7, u32::from(residue.budget));
                residue_stream(self.w, residue);
            }
            _ => {}
        }
    }

    /// The whole plane from a spec, then the 32-bit alignment.
    pub fn plane(&mut self, spec: &PlaneSpec) {
        assert_eq!(
            spec.rows.len(),
            self.geom.bh,
            "one row of entries a block row"
        );
        self.coders(&spec.coders);
        let rows: Vec<Takes> = spec
            .rows
            .iter()
            .map(|row| {
                let mut t = Takes::default();
                for b in row {
                    t.block(b);
                }
                t
            })
            .collect();
        // Each bundle's values over the whole plane, how many are written so
        // far, how many sit queued at the row's start, and whether it closed.
        let all: Vec<Vec<i16>> = (0..BUNDLES)
            .map(|b| rows.iter().flat_map(|t| t.bundles[b].clone()).collect())
            .collect();
        let mut sent = [0usize; BUNDLES];
        let mut queued = [0usize; BUNDLES];
        let mut closed = [false; BUNDLES];
        for (by, row) in spec.rows.iter().enumerate() {
            for b in 0..BUNDLES {
                let need = |r: usize| rows[r].bundles[b].len();
                if !closed[b] && queued[b] == 0 {
                    let max = (1usize << self.geom.widths[b]) - 1;
                    // Whole rows: up to the first that needs values, then
                    // (ahead) as many more as the count field holds.
                    let mut n = 0;
                    for r in by..rows.len() {
                        if n + need(r) > max {
                            break;
                        }
                        n += need(r);
                        if n > 0 && spec.refill == Refill::PerRow {
                            break;
                        }
                    }
                    let rest: usize = (by..rows.len()).map(need).sum();
                    assert!(n > 0 || rest == 0, "a row's values pass the count field");
                    let values = all[b][sent[b]..sent[b] + n].to_vec();
                    self.refill(b, &values, spec.coding[b]);
                    closed[b] = n == 0;
                    sent[b] += n;
                    queued[b] = n;
                }
                // A row taking more than is queued is a test's own doing; the
                // decoder refuses it.
                queued[b] -= need(by).min(queued[b]);
            }
            for blk in row {
                self.block_stream(blk);
            }
        }
        self.w.align_to(32);
    }
}

fn run_stream(w: &mut BitWriter, rb: &RunBlock) {
    w.put(4, u32::from(rb.scan));
    for run in &rb.runs {
        w.put_bit(matches!(run, Run::Same { .. }));
    }
}

fn dct_stream(w: &mut BitWriter, d: &Dct) {
    let by_scan: [i32; 64] = std::array::from_fn(|k| d.coefficients[COEF_SCAN[k] as usize]);
    coefficient_stream(w, &by_scan);
    w.put(4, u32::from(d.quantiser));
}

/// A work list entry, as the encoders keep them: the kind and its first scan
/// position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Set {
    Span20(usize),
    Span16(usize),
    Quad(usize),
    One(usize),
}

impl Set {
    fn positions(self) -> std::ops::Range<usize> {
        match self {
            Set::Span20(k) => k..k + 20,
            Set::Span16(k) => k..k + 16,
            Set::Quad(k) => k..k + 4,
            Set::One(k) => k..k + 1,
        }
    }
}

/// The coefficient coder's encoder, the page's pseudocode over a plain
/// list: `c` by SCAN position (index 0 ignored), each magnitude under 2^15.
pub fn coefficient_stream(w: &mut BitWriter, c: &[i32; 64]) {
    let top = c[1..].iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    let levels = 32 - top.leading_zeros();
    assert!(levels < 16, "a coefficient of {top} needs {levels} levels");
    w.put(4, levels);
    let mut work = vec![
        Set::Span20(4),
        Set::Span20(24),
        Set::Span20(44),
        Set::One(1),
        Set::One(2),
        Set::One(3),
    ];
    for b in (0..levels).rev() {
        let sig = |k: usize| c[k].unsigned_abs() >= 1 << b;
        let value = |w: &mut BitWriter, v: i32| {
            if b > 0 {
                w.put(b, v.unsigned_abs() - (1 << b));
            }
            w.put_bit(v < 0);
        };
        let quad = |w: &mut BitWriter, work: &mut Vec<Set>, i: &mut usize, k: usize| {
            for (j, &v) in c.iter().enumerate().skip(k).take(4) {
                if sig(j) {
                    w.put_bit(false);
                    value(w, v);
                } else {
                    w.put_bit(true);
                    work.insert(0, Set::One(j));
                    *i += 1;
                }
            }
        };
        let mut i = 0;
        while i < work.len() {
            let set = work[i];
            let s = set.positions().any(sig);
            w.put_bit(s);
            if !s {
                i += 1;
                continue;
            }
            match set {
                Set::Span20(k) => {
                    work[i] = Set::Span16(k + 4);
                    quad(w, &mut work, &mut i, k);
                }
                Set::Span16(k) => {
                    work[i] = Set::Quad(k);
                    work.extend([Set::Quad(k + 4), Set::Quad(k + 8), Set::Quad(k + 12)]);
                }
                Set::Quad(k) => {
                    work.remove(i);
                    quad(w, &mut work, &mut i, k);
                }
                Set::One(k) => {
                    work.remove(i);
                    value(w, c[k]);
                }
            }
        }
    }
}

/// The residue coder's encoder (video1.md, The residue coder), after the
/// 7-bit budget: the start mask, then at each mask the refinements and the
/// walk, stopping after `budget + 1` updates. Answers the values the decoder
/// ends with, at natural positions, as the page has them: signed bytes, each
/// start and refinement wrapped, a refinement moving away from zero as the
/// byte reads.
pub fn residue_stream(w: &mut BitWriter, r: &Residue) -> [i8; 64] {
    w.put(3, u32::from(r.start));
    let target: [i32; 64] = r.values.map(i32::from);
    let at = |k: usize| COEF_SCAN[k] as usize;
    let mut out = [0i8; 64];
    let mut started: Vec<usize> = Vec::new();
    let mut budget = i32::from(r.budget);
    let mut work = vec![
        Set::Span20(4),
        Set::Span20(24),
        Set::Span20(44),
        Set::Quad(0),
    ];
    let mut mask = 1i32 << r.start;
    loop {
        for p in started.clone() {
            let set = target[p].abs() & mask != 0;
            w.put_bit(set);
            if set {
                let v = i32::from(out[p]);
                out[p] = (if v < 0 { v - mask } else { v + mask }) as i8;
                budget -= 1;
                if budget < 0 {
                    return out;
                }
            }
        }
        let mut i = 0;
        while i < work.len() {
            let sig = |k: usize, started: &[usize]| {
                target[at(k)].abs() >= mask && !started.contains(&at(k))
            };
            let set = work[i];
            let s = set.positions().any(|k| sig(k, &started));
            w.put_bit(s);
            if !s {
                i += 1;
                continue;
            }
            // Gives scan position k its value; true when the budget is spent.
            let mut give = |w: &mut BitWriter, k: usize, started: &mut Vec<usize>| {
                let p = at(k);
                started.push(p);
                w.put_bit(target[p] < 0);
                out[p] = (if target[p] < 0 { -mask } else { mask }) as i8;
                budget -= 1;
                budget < 0
            };
            match set {
                Set::Span20(k) | Set::Quad(k) => {
                    if let Set::Span20(_) = set {
                        work[i] = Set::Span16(k + 4);
                    } else {
                        work.remove(i);
                    }
                    for j in k..k + 4 {
                        if sig(j, &started) {
                            w.put_bit(false);
                            if give(w, j, &mut started) {
                                return out;
                            }
                        } else {
                            w.put_bit(true);
                            work.insert(0, Set::One(j));
                            i += 1;
                        }
                    }
                }
                Set::Span16(k) => {
                    work[i] = Set::Quad(k);
                    work.extend([Set::Quad(k + 4), Set::Quad(k + 8), Set::Quad(k + 12)]);
                }
                Set::One(k) => {
                    work.remove(i);
                    if give(w, k, &mut started) {
                        return out;
                    }
                }
            }
        }
        if mask == 1 {
            return out;
        }
        mask >>= 1;
    }
}

/// A frame's three planes. The packet codes them luma, `v`, `u` (the first
/// chroma plane is the output's V).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub y: PlaneSpec,
    pub v: PlaneSpec,
    pub u: PlaneSpec,
}

/// A whole video packet for a `width` by `height` picture: the lead word
/// (the byte length of itself and the luma plane), then luma, V and U, each
/// aligned to 32 bits.
pub fn packet(width: usize, height: usize, pic: &Picture) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.put(32, 0);
    PlaneWriter::new(&mut w, width, width.div_ceil(8), height.div_ceil(8)).plane(&pic.y);
    let lead = (w.len_bits() / 8) as u32;
    for p in [&pic.v, &pic.u] {
        PlaneWriter::new(&mut w, width >> 1, width.div_ceil(16), height.div_ceil(16)).plane(p);
    }
    let mut bytes = w.finish_words();
    bytes[..4].copy_from_slice(&lead.to_le_bytes());
    bytes
}

/// A whole Bink 1 movie of these pictures, the first a keyframe, through the
/// container writer.
pub fn movie(width: u32, height: u32, pictures: &[Picture]) -> Vec<u8> {
    let mut m = Movie::new(Family::Bink1, b'i', width, height);
    for (i, p) in pictures.iter().enumerate() {
        let video = packet(width as usize, height as usize, p);
        m = m.frame(FrameSpec::new(i == 0, vec![], video));
    }
    m.build()
}
