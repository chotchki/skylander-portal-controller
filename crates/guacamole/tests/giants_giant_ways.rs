//! A Giant's ways on the landed levels (openspec AS.3472): each level's
//! walkable ground flooded from its start twice, once for a small hero and
//! once for the `CRUSHER` Giant's own solid, by the rules `way_to` walks by (cells a
//! metre across, a step up to 0.7 m and down to 4 m, never through a wall
//! at knee height, a body wider than Eruptor's only where his solid fits),
//! and each flood walked back: the cells from which its core (its largest
//! region every cell of which reaches every other: the level's main
//! ground, wherever the start was) can be reached again. A Giant's trap is a cell his flood reaches and can't walk
//! back from where a small hero's can (a ledge he drops to and can't climb
//! out of, a gap he fits one way); a place he can't follow is ground a
//! small hero reaches and he doesn't. Each is printed as regions (cells
//! joined across the ground), the larger first, at their middle as three
//! numbers. Neither flood rides a pad, a teleporter or a scene, and each
//! stands the world as it holds at the start, so a pit only a pad leaves is
//! a trap for both and drops out. Ignored by default; it reads
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_giant_ways -- --ignored --nocapture --test-threads=4`

use std::collections::{HashMap, HashSet, VecDeque};

use guac_motion::ground;
use guac_motion::seam::{PhysicsSeam, Pose, Vec3};
use guac_motion::solid::HavokSolid;
use guac_script::Mode;

mod common;

use common::*;

/// The most cells a flood takes: 120,000 m² of ground.
const CAP: usize = 120_000;
/// A region smaller than this many cells is a corner, not a place.
const PLACE: usize = 12;

fn setup(character: Option<Character>) -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        character,
        ..Setup::default()
    }
}

/// The level as its start stands with `character` joined and set down.
fn joined(level: &str, character: Option<Character>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, level, setup(character));
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    run.join().unwrap();
    if level == "level_214_tutotial_2" {
        let stops = skip_214s_intro(&mut run);
        assert!(stops.is_empty(), "{stops:#?}");
    }
    // Past his opening: on his feet, no scene up or holding him (208's
    // suite's wait).
    for k in 0..6000u32 {
        let free = !run.hero().hung
            && run.hero().pivot.length() > 1.0
            && scene_of(&run).is_none()
            && !guacamole::anchors::scene_holds(&run.vm);
        if k > 200 && free {
            break;
        }
        run.step_play().unwrap();
    }
    for _ in 0..120 {
        run.step_play().unwrap();
    }
    run
}

fn key(p: Vec3) -> (i32, i32, i32) {
    (
        p.x.floor() as i32,
        (p.y / 1.5).floor() as i32,
        p.z.floor() as i32,
    )
}

/// The cells reached from `from` and, for each, the cells it steps to.
struct Flood {
    cells: Vec<Vec3>,
    index: HashMap<(i32, i32, i32), usize>,
    to: Vec<Vec<usize>>,
    capped: bool,
}

/// `way_to`'s step from `p` in each of the four ways, with `body` fitting
/// at the cell where it's a Giant's.
fn steps(run: &Run, p: Vec3, body: Option<&HavokSolid>) -> Vec<Vec3> {
    let world = &run.bench.world;
    let mut out = Vec::new();
    for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let over = p + Vec3::new(dx, 0.7, dz);
        let Some(hit) = ground::ray(world, over, Vec3::NEG_Y, 4.7, &[HERO_BODY]) else {
            continue;
        };
        if hit.normal.y < 0.65 || p.y - hit.point.y > 4.0 {
            continue;
        }
        let to = hit.point;
        let (a, b) = (
            p + Vec3::Y * 0.8,
            Vec3::new(to.x, to.y.max(p.y) + 0.8, to.z),
        );
        if ground::ray(world, a, b - a, (b - a).length(), &[HERO_BODY]).is_some() {
            continue;
        }
        let knee = to + Vec3::Y * 0.8;
        let walled = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .iter()
            .any(|d| ground::ray(world, knee, *d, CLEAR, &[HERO_BODY]).is_some());
        let fits = body.is_none_or(|solid| {
            let pose = Pose::new(to + Vec3::Y * 0.7 + solid.centre, solid.rotation);
            world
                .contacts(&solid.shape, pose, 0.0, &[HERO_BODY])
                .iter()
                .all(|c| c.normal.y > 0.65)
        });
        if !walled && fits {
            out.push(to);
        }
    }
    out
}

fn flood(run: &Run, from: Vec3, body: Option<&HavokSolid>) -> Flood {
    let mut f = Flood {
        cells: vec![from],
        index: HashMap::from([(key(from), 0)]),
        to: vec![Vec::new()],
        capped: false,
    };
    let mut queue = VecDeque::from([0usize]);
    while let Some(at) = queue.pop_front() {
        for to in steps(run, f.cells[at], body) {
            let k = key(to);
            let j = match f.index.get(&k) {
                Some(&j) => j,
                None if f.cells.len() >= CAP => {
                    f.capped = true;
                    continue;
                }
                None => {
                    f.index.insert(k, f.cells.len());
                    f.cells.push(to);
                    f.to.push(Vec::new());
                    queue.push_back(f.cells.len() - 1);
                    f.cells.len() - 1
                }
            };
            f.to[at].push(j);
        }
    }
    f
}

impl Flood {
    fn reversed(&self) -> Vec<Vec<usize>> {
        let mut from: Vec<Vec<usize>> = vec![Vec::new(); self.cells.len()];
        for (a, tos) in self.to.iter().enumerate() {
            for &b in tos {
                from[b].push(a);
            }
        }
        from
    }

    /// The flood's largest strongly joined region (every cell of it reaches
    /// every other): the level's main ground, wherever the start was (201's
    /// landing is a drop no one climbs back up).
    fn core(&self) -> HashSet<usize> {
        let n = self.cells.len();
        // Kosaraju, both passes without recursion.
        let mut order = Vec::with_capacity(n);
        let mut seen = vec![false; n];
        for s in 0..n {
            if seen[s] {
                continue;
            }
            seen[s] = true;
            let mut stack = vec![(s, 0usize)];
            while let Some((v, i)) = stack.pop() {
                if i < self.to[v].len() {
                    stack.push((v, i + 1));
                    let w = self.to[v][i];
                    if !seen[w] {
                        seen[w] = true;
                        stack.push((w, 0));
                    }
                } else {
                    order.push(v);
                }
            }
        }
        let from = self.reversed();
        let mut comp = vec![usize::MAX; n];
        let mut sizes = Vec::new();
        for &s in order.iter().rev() {
            if comp[s] != usize::MAX {
                continue;
            }
            let c = sizes.len();
            let mut size = 0;
            let mut stack = vec![s];
            comp[s] = c;
            while let Some(v) = stack.pop() {
                size += 1;
                for &w in &from[v] {
                    if comp[w] == usize::MAX {
                        comp[w] = c;
                        stack.push(w);
                    }
                }
            }
            sizes.push(size);
        }
        let big = (0..sizes.len()).max_by_key(|c| sizes[*c]).unwrap_or(0);
        (0..n).filter(|v| comp[*v] == big).collect()
    }

    /// The cells from which its core is reached.
    fn back(&self) -> HashSet<usize> {
        let from = self.reversed();
        let mut seen = self.core();
        let mut queue: VecDeque<usize> = seen.iter().copied().collect();
        while let Some(at) = queue.pop_front() {
            for &a in &from[at] {
                if seen.insert(a) {
                    queue.push_back(a);
                }
            }
        }
        seen
    }

    fn keys(&self, of: impl Iterator<Item = usize>) -> HashSet<(i32, i32, i32)> {
        of.map(|i| key(self.cells[i])).collect()
    }
}

/// Cells joined across the ground (a neighbour a metre off at a height a
/// layer either way), largest first: each region's size and middle.
fn regions(cells: &[Vec3]) -> Vec<(usize, Vec3)> {
    let at: HashMap<(i32, i32, i32), Vec3> = cells.iter().map(|c| (key(*c), *c)).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &k in at.keys() {
        if !seen.insert(k) {
            continue;
        }
        let (mut n, mut sum) = (0usize, Vec3::ZERO);
        let mut queue = VecDeque::from([k]);
        while let Some(c) = queue.pop_front() {
            n += 1;
            sum += at[&c];
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1)] {
                for ly in -1..=1 {
                    let nk = (c.0 + dx, c.1 + dy + ly, c.2 + dz);
                    if at.contains_key(&nk) && seen.insert(nk) {
                        queue.push_back(nk);
                    }
                }
            }
        }
        out.push((n, sum / n as f32));
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.0));
    out
}

/// What a Giant meets on `level`: his traps and the places he can't follow,
/// each a region of [`PLACE`] cells or more.
struct Ways {
    traps: Vec<(usize, Vec3)>,
    cant_follow: Vec<(usize, Vec3)>,
}

fn ways(level: &str) -> Ways {
    let started = std::time::Instant::now();
    println!("{level}: load at start {}", load());
    let small = joined(level, None);
    let from = small.hero().pivot;
    println!("{level}: from {from}");
    // A flood from a hero held off the ground (209's opening hands him to a
    // machine he rides, hung on it) measures nothing: say so, don't pass.
    assert!(
        !small.hero().hung,
        "{level}: he starts held off the ground at {from}"
    );
    let s = flood(&small, from, None);
    assert!(
        s.cells.len() >= PLACE,
        "{level}: the flood from {from} took {} cells",
        s.cells.len()
    );
    let s_back = s.back();
    let s_traps = s.keys((0..s.cells.len()).filter(|i| !s_back.contains(i)));
    let giant = joined(level, Some(CRUSHER));
    let solid = *giant.hero().solid();
    let g = flood(&giant, from, Some(&solid));
    let g_back = g.back();
    let g_keys = g.keys(0..g.cells.len());
    let traps: Vec<Vec3> = (0..g.cells.len())
        .filter(|i| !g_back.contains(i))
        .map(|i| g.cells[i])
        .filter(|c| !s_traps.contains(&key(*c)))
        .collect();
    let cant: Vec<Vec3> = s
        .cells
        .iter()
        .copied()
        .filter(|c| !g_keys.contains(&key(*c)))
        .collect();
    let big = |r: Vec<(usize, Vec3)>| r.into_iter().filter(|r| r.0 >= PLACE).collect::<Vec<_>>();
    let w = Ways {
        traps: big(regions(&traps)),
        cant_follow: big(regions(&cant)),
    };
    println!(
        "{level}: small {} cells{} ({} can't walk back), Giant {} cells{} ({} can't walk back); {} Giant-only trap cells in {} places, {} cells he can't follow in {} places; {:.1} s, load {}",
        s.cells.len(),
        if s.capped { " capped" } else { "" },
        s.cells.len() - s_back.len(),
        g.cells.len(),
        if g.capped { " capped" } else { "" },
        g.cells.len() - g_back.len(),
        traps.len(),
        w.traps.len(),
        cant.len(),
        w.cant_follow.len(),
        started.elapsed().as_secs_f64(),
        load()
    );
    for (n, c) in &w.traps {
        println!("  TRAP {n} cells at ({:.1}, {:.1}, {:.1})", c.x, c.y, c.z);
    }
    for (n, c) in &w.cant_follow {
        println!(
            "  CAN'T FOLLOW {n} cells at ({:.1}, {:.1}, {:.1})",
            c.x, c.y, c.z
        );
    }
    w
}

macro_rules! giant_ways {
    ($($name:ident: $level:expr;)*) => {$(
        #[test]
        #[ignore = "reads the Giants dump"]
        fn $name() {
            let w = ways($level);
            assert!(w.traps.is_empty(), "{:?}", w.traps);
        }
    )*};
}

// Level 209 is off the list: its opening hands him to the first machine,
// hung on it, and its ground starts at the ride's end (openspec AS.3602).
giant_ways! {
    level_213_holds_no_giant_trap: "level_213_tutotial";
    level_214_holds_no_giant_trap: "level_214_tutotial_2";
    level_201_holds_no_giant_trap: "level_201";
    level_205_holds_no_giant_trap: "level_205_piratecards";
    level_208_holds_no_giant_trap: "level_208_ice";
    level_210_holds_no_giant_trap: "level_210_thevillage";
    the_hub_holds_no_giant_trap: "level_hub_2_stage_1";
}
