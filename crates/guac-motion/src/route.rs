//! A creature's way round what stands between it and the point its `move
//! to` names (openspec AS.1543), when the straight way is blocked: the
//! original's engine routes it (the levels place `SmartPath_` hints at
//! corners and ramps that no script reads, each a lone polyline, no graph),
//! by a rule unread. Ours: A* over the walkable ground on a grid of cells,
//! each cell found by a ray down, a step between two cells only up or down
//! as far as the creature walks, never through a solid at knee height and
//! never past one closer than its clearance; the search ends at the first
//! cell that sees the point straight, and the way is pulled tight to the
//! cells it can walk between in a straight line. A [`Search`] goes on
//! over steps, [`RAYS_A_STEP`] rays a step, so no step pays a whole one.
//! Stand-in ledger: `creature-paths`.
//!
//! A hero's way (openspec AV.10, the test driver `guac-drive`'s) is the same
//! search on [`Grid::HERO`] with a [`Fit`]: his own solid has to fit at
//! each cell, as the disc tests' flood (`way_to`) checks a Giant. Added
//! beside the creatures': a search made by [`Search::new`] or [`find`] has
//! no fit and walks exactly as before.

use std::collections::{BinaryHeap, HashMap};

use crate::ground::{self, MAX_SLOPE_COS};
use crate::seam::{BodyId, PhysicsSeam, Pose, Quat, Shape, Vec3};

/// The search's sizes, metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// A cell's side.
    pub cell: f32,
    /// How far up a step between two cells may go, and down.
    pub step_up: f32,
    pub step_down: f32,
    /// How far from a solid a cell lies at knee height, at least.
    pub clear: f32,
    /// The knee: how far over the ground the lines are tested.
    pub knee: f32,
    /// How far across the ground from the start a cell may lie.
    pub reach: f32,
    /// How many cells the search opens at most.
    pub cap: usize,
}

impl Grid {
    /// A creature's: half-metre cells, a 0.5 m step up and 1 m down (no
    /// jump, no drop off a ledge it couldn't walk), 30 m round its place, 3,000
    /// cells at most.
    pub const CREATURE: Grid = Grid {
        cell: 0.5,
        step_up: 0.5,
        step_down: 1.0,
        clear: 0.4,
        knee: 0.5,
        reach: 30.0,
        cap: 3000,
    };

    /// A hero's, as the disc tests' flood walks him (openspec AV.10): metre
    /// cells, a 0.7 m step up and 4 m down (he drops off a ledge a creature
    /// wouldn't), clear of a wall by 0.6 m at a 0.8 m knee, 200 m round his
    /// place and 40,000 cells at most.
    pub const HERO: Grid = Grid {
        cell: 1.0,
        step_up: 0.7,
        step_down: 4.0,
        clear: 0.6,
        knee: 0.8,
        reach: 200.0,
        cap: 40_000,
    };
}

/// A solid that has to fit at a cell for the cell to be walked (openspec
/// AV.10, from the disc tests' `way_to`, AS.1879): the shape at the cell
/// lifted by `lift`, its centre `centre` over the pivot and turned by
/// `rotation`, touching nothing but ground (every contact's normal more
/// than 0.65 up). A Giant's capsule needs room a small hero's knee rays
/// don't see: a gap in a rail, a cell deep in a push block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub shape: Shape,
    pub centre: Vec3,
    pub rotation: Quat,
    pub lift: f32,
}

impl Fit {
    /// Whether the shape fits standing at `at`.
    pub fn fits(&self, seam: &dyn PhysicsSeam, at: Vec3, exclude: &[BodyId]) -> bool {
        let pose = Pose::new(at + Vec3::Y * self.lift + self.centre, self.rotation);
        seam.contacts(&self.shape, pose, 0.0, exclude)
            .iter()
            .all(|c| c.normal.y > 0.65)
    }
}

/// Whether `a` sees `b` across the ground: a line at knee height meets
/// nothing between them, and their heights are within a step.
pub fn sees(seam: &dyn PhysicsSeam, a: Vec3, b: Vec3, grid: &Grid, exclude: &[BodyId]) -> bool {
    let (from, to) = (a + Vec3::Y * grid.knee, b + Vec3::Y * grid.knee);
    let d = to - from;
    let len = d.length();
    len < 1e-4 || seam.ray(from, d / len, len, exclude).is_none()
}

/// Whether a creature can walk straight from `a` to `b`: it sees `b`, and
/// every half cell along the line short of `b` has walkable ground under it
/// within a step of the last (`b` itself may stand over none: openspec
/// AS.1543, 201's hero at Setup_005 stood on the crack between two floors,
/// no ground under his pivot, and no search could end at him).
pub fn walkable_line(
    seam: &dyn PhysicsSeam,
    a: Vec3,
    b: Vec3,
    grid: &Grid,
    exclude: &[BodyId],
) -> bool {
    if !sees(seam, a, b, grid, exclude) {
        return false;
    }
    let flat = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let n = (flat.length() / (grid.cell * 0.5)).ceil().max(1.0) as usize;
    let mut y = a.y;
    for i in 1..n {
        let t = i as f32 / n as f32;
        let p = Vec3::new(a.x + flat.x * t, y, a.z + flat.z * t);
        match floor(seam, p, grid, exclude) {
            Some(g) if g.y - y <= grid.step_up => y = g.y,
            _ => return false,
        }
    }
    true
}

/// [`walkable_line`], and with a fit his solid fits at every half cell of
/// the line and at its end (a creature's search has none, and walks by
/// [`walkable_line`] alone as before).
fn walkable_fitting(
    seam: &dyn PhysicsSeam,
    a: Vec3,
    b: Vec3,
    grid: &Grid,
    exclude: &[BodyId],
    fit: Option<&Fit>,
) -> bool {
    if !walkable_line(seam, a, b, grid, exclude) {
        return false;
    }
    let Some(fit) = fit else {
        return true;
    };
    let flat = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    let n = (flat.length() / (grid.cell * 0.5)).ceil().max(1.0) as usize;
    let mut y = a.y;
    for i in 1..=n {
        let t = i as f32 / n as f32;
        let p = Vec3::new(a.x + flat.x * t, y, a.z + flat.z * t);
        let at = floor(seam, p, grid, exclude).unwrap_or(p);
        y = at.y;
        if !fit.fits(seam, at, exclude) {
            return false;
        }
    }
    true
}

/// The walkable ground under `p` within a step of its height.
fn floor(seam: &dyn PhysicsSeam, p: Vec3, grid: &Grid, exclude: &[BodyId]) -> Option<Vec3> {
    let over = p + Vec3::Y * (grid.step_up + 0.1);
    let hit = ground::ray(
        seam,
        over,
        Vec3::NEG_Y,
        grid.step_up + grid.step_down + 0.1,
        exclude,
    )?;
    (hit.normal.y >= MAX_SLOPE_COS).then_some(hit.point)
}

type Key = (i32, i32, i32);

fn key(p: Vec3, cell: f32) -> Key {
    (
        (p.x / cell).floor() as i32,
        (p.y / 1.5).floor() as i32,
        (p.z / cell).floor() as i32,
    )
}

#[derive(Debug, Clone, PartialEq)]
struct Open(f32, usize);

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Open {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

/// Rays a search may cast in one step, over every walker (openspec
/// AS.1543, the as-paths review): about 1 ms a step at most on the M3
/// Max's release profile (p99 over 2,477 searches from the enemies' places
/// on 201, 203, 205, 208 and 214), where a search run whole in one step
/// cost up to 102 ms (205). A search past it goes on at the next step
/// ([`Search::advance`]), giving up after 162 steps at most there; the
/// count, not the clock, so every run walks the same way.
pub const RAYS_A_STEP: u32 = 1_500;

/// A seam that counts the rays asked of it.
struct Counted<'a> {
    seam: &'a dyn PhysicsSeam,
    rays: std::cell::Cell<u32>,
}

impl PhysicsSeam for Counted<'_> {
    fn cast(
        &self,
        shape: &crate::seam::Shape,
        from: crate::seam::Pose,
        motion: Vec3,
        contact_distance: f32,
        exclude: &[BodyId],
    ) -> Option<crate::seam::Cast> {
        self.seam
            .cast(shape, from, motion, contact_distance, exclude)
    }

    fn contacts(
        &self,
        shape: &crate::seam::Shape,
        at: crate::seam::Pose,
        distance: f32,
        exclude: &[BodyId],
    ) -> Vec<crate::seam::ContactPlane> {
        self.seam.contacts(shape, at, distance, exclude)
    }

    fn ray(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        exclude: &[BodyId],
    ) -> Option<crate::seam::RayHit> {
        self.rays.set(self.rays.get() + 1);
        self.seam.ray(origin, direction, max_distance, exclude)
    }

    fn overlaps(
        &self,
        shape: &crate::seam::Shape,
        at: crate::seam::Pose,
        exclude: &[BodyId],
    ) -> Vec<BodyId> {
        self.seam.overlaps(shape, at, exclude)
    }

    fn ray_grown(
        &self,
        origin: Vec3,
        direction: Vec3,
        max_distance: f32,
        grow: f32,
        exclude: &[BodyId],
    ) -> Option<crate::seam::RayHit> {
        self.rays.set(self.rays.get() + 1);
        self.seam
            .ray_grown(origin, direction, max_distance, grow, exclude)
    }
}

/// Where a [`Search`] stands after [`Search::advance`].
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// Its rays spent for this step; it goes on at the next.
    Pending,
    /// The way ([`find`]'s), empty when the line is clear.
    Found(Vec<Vec3>),
    /// No cell within reach sees the point.
    NoWay,
}

/// [`find`] spread over steps: the open set, the cells and their parents
/// kept between calls, each call casting about as many rays as it's given.
#[derive(Debug, Clone)]
pub struct Search {
    from: Vec3,
    /// The point it searches for.
    pub to: Vec3,
    lined: bool,
    cells: Vec<Vec3>,
    parent: Vec<usize>,
    cost: Vec<f32>,
    seen: HashMap<Key, usize>,
    open: BinaryHeap<Open>,
    /// What has to fit at each cell: none for a creature.
    fit: Option<Fit>,
}

impl PartialEq for Search {
    /// Two searches are the same search when they look for the same point
    /// from the same place and stand as far on.
    fn eq(&self, o: &Self) -> bool {
        self.from == o.from && self.to == o.to && self.cells == o.cells && self.lined == o.lined
    }
}

impl Search {
    pub fn new(from: Vec3, to: Vec3, grid: &Grid) -> Self {
        Search {
            from,
            to,
            lined: false,
            cells: vec![from],
            parent: vec![0],
            cost: vec![0.0],
            seen: HashMap::from([(key(from, grid.cell), 0usize)]),
            open: BinaryHeap::from([Open(from.distance(to), 0)]),
            fit: None,
        }
    }

    /// [`Search::new`] where `fit` has to fit at each cell it opens (a
    /// hero's way, openspec AV.10).
    pub fn fitting(from: Vec3, to: Vec3, grid: &Grid, fit: Fit) -> Self {
        Search {
            fit: Some(fit),
            ..Search::new(from, to, grid)
        }
    }

    /// Goes on with the search, casting rays until `budget` is spent (it
    /// may go over by one cell's worth: its 8 neighbours' rays and one
    /// line to the point), and takes what it cast off `budget`.
    pub fn advance(
        &mut self,
        seam: &dyn PhysicsSeam,
        grid: &Grid,
        exclude: &[BodyId],
        budget: &mut u32,
    ) -> Progress {
        let seam = Counted {
            seam,
            rays: std::cell::Cell::new(0),
        };
        let out = self.run(&seam, grid, exclude, *budget);
        *budget = budget.saturating_sub(seam.rays.get());
        out
    }

    fn run(&mut self, seam: &Counted, grid: &Grid, exclude: &[BodyId], budget: u32) -> Progress {
        let (from, to) = (self.from, self.to);
        let fit = self.fit;
        if !self.lined {
            self.lined = true;
            if walkable_fitting(seam, from, to, grid, exclude, fit.as_ref()) {
                return Progress::Found(Vec::new());
            }
        }
        let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
        let mut end = None;
        while seam.rays.get() < budget {
            let Some(Open(_, at)) = self.open.pop() else {
                return Progress::NoWay;
            };
            let p = self.cells[at];
            if at != 0
                && (p.y - to.y).abs() < grid.step_up + grid.step_down + 1.0
                && walkable_fitting(seam, p, to, grid, exclude, fit.as_ref())
            {
                end = Some(at);
                break;
            }
            if self.cells.len() >= grid.cap {
                return Progress::NoWay;
            }
            for (dx, dz) in [
                (1.0f32, 0.0f32),
                (-1.0, 0.0),
                (0.0, 1.0),
                (0.0, -1.0),
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
            ] {
                let q = p + Vec3::new(dx * grid.cell, 0.0, dz * grid.cell);
                if flat(q, from) > grid.reach {
                    continue;
                }
                let Some(g) = floor(seam, q, grid, exclude) else {
                    continue;
                };
                if self.seen.contains_key(&key(g, grid.cell)) {
                    continue;
                }
                // Down, the ray's own reach is the step down.
                if g.y - p.y > grid.step_up {
                    continue;
                }
                if !sees(seam, p, Vec3::new(g.x, g.y.max(p.y), g.z), grid, exclude) {
                    continue;
                }
                let knee = g + Vec3::Y * grid.knee;
                let walled = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
                    .iter()
                    .any(|d| seam.ray(knee, *d, grid.clear, exclude).is_some());
                if walled {
                    continue;
                }
                if fit.is_some_and(|f| !f.fits(seam, g, exclude)) {
                    continue;
                }
                let c = self.cost[at] + p.distance(g);
                self.seen.insert(key(g, grid.cell), self.cells.len());
                self.cells.push(g);
                self.parent.push(at);
                self.cost.push(c);
                self.open
                    .push(Open(c + g.distance(to), self.cells.len() - 1));
            }
        }
        let Some(end) = end else {
            return Progress::Pending;
        };
        let mut way = vec![self.cells[end]];
        let mut at = end;
        while at != 0 {
            at = self.parent[at];
            way.push(self.cells[at]);
        }
        way.reverse();
        Progress::Found(pulled(seam, &way, grid, exclude, fit.as_ref()))
    }
}

impl Search {
    /// After [`Progress::NoWay`], the way to the opened cell nearest the
    /// point (ties to the earlier opened), pulled tight; empty when that's
    /// where it started. A hero's walk's fallback (openspec AV.22): the disc
    /// tests' flood walked a Giant to its nearest fitting cell and then
    /// straight on, down slopes where no cell fits him. No creature's search
    /// asks it.
    pub fn nearest(&self, seam: &dyn PhysicsSeam, grid: &Grid, exclude: &[BodyId]) -> Vec<Vec3> {
        let to = self.to;
        let end = (0..self.cells.len())
            .min_by(|a, b| {
                self.cells[*a]
                    .distance(to)
                    .total_cmp(&self.cells[*b].distance(to))
                    .then(a.cmp(b))
            })
            .unwrap_or(0);
        let mut way = vec![self.cells[end]];
        let mut at = end;
        while at != 0 {
            at = self.parent[at];
            way.push(self.cells[at]);
        }
        way.reverse();
        pulled(seam, &way, grid, exclude, self.fit.as_ref())
    }
}

/// The way from `from` (a creature standing on the ground) to `to` round
/// what stands between: the waypoints to walk to in turn, the last one a
/// place that sees `to`; none when no cell within reach sees it. Empty when
/// `from` walks straight to it. A [`Search`] run to its end in one call.
pub fn find(
    seam: &dyn PhysicsSeam,
    from: Vec3,
    to: Vec3,
    grid: &Grid,
    exclude: &[BodyId],
) -> Option<Vec<Vec3>> {
    let mut search = Search::new(from, to, grid);
    loop {
        let mut budget = u32::MAX;
        match search.advance(seam, grid, exclude, &mut budget) {
            Progress::Pending => continue,
            Progress::Found(way) => return Some(way),
            Progress::NoWay => return None,
        }
    }
}

/// [`find`] where `fit` has to fit at every cell of the way but `from`
/// (a hero's way, openspec AV.10).
pub fn find_fitting(
    seam: &dyn PhysicsSeam,
    from: Vec3,
    to: Vec3,
    grid: &Grid,
    fit: Fit,
    exclude: &[BodyId],
) -> Option<Vec<Vec3>> {
    let mut search = Search::fitting(from, to, grid, fit);
    loop {
        let mut budget = u32::MAX;
        match search.advance(seam, grid, exclude, &mut budget) {
            Progress::Pending => continue,
            Progress::Found(way) => return Some(way),
            Progress::NoWay => return None,
        }
    }
}

/// `way` (from its start) cut to the cells a creature walks between in a
/// straight line, the start left off.
fn pulled(
    seam: &dyn PhysicsSeam,
    way: &[Vec3],
    grid: &Grid,
    exclude: &[BodyId],
    fit: Option<&Fit>,
) -> Vec<Vec3> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 1 < way.len() {
        let mut next = at + 1;
        for j in (at + 2..way.len()).rev() {
            if walkable_fitting(seam, way[at], way[j], grid, exclude, fit) {
                next = j;
                break;
            }
        }
        out.push(way[next]);
        at = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parry::ParryWorld;
    use crate::seam::{Body, BodyKind, Collider, Pose, Quat, Shape};

    fn block(id: u32, kind: BodyKind, min: Vec3, max: Vec3) -> Body {
        Body {
            id: BodyId(id),
            kind,
            collider: Collider::Convex(Shape::Box {
                half_extents: (max - min) * 0.5,
                margin: 0.0,
            }),
            pose: Pose::new((min + max) * 0.5, Quat::IDENTITY),
        }
    }

    /// A 60 m floor at y 0 and a 3 m wall along z at x 0, from z -10 to 10.
    fn walled(extra: &[Body]) -> ParryWorld {
        let mut b = vec![
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(30.0, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, -10.0),
                Vec3::new(0.5, 3.0, 10.0),
            ),
        ];
        b.extend_from_slice(extra);
        ParryWorld::new(&b).unwrap()
    }

    fn length(from: Vec3, way: &[Vec3]) -> f32 {
        let mut at = from;
        let mut l = 0.0;
        for p in way {
            l += at.distance(*p);
            at = *p;
        }
        l
    }

    #[test]
    fn a_clear_line_needs_no_way() {
        let w = walled(&[]);
        let way = find(
            &w,
            Vec3::new(-5.0, 0.0, 12.0),
            Vec3::new(5.0, 0.0, 12.0),
            &Grid::CREATURE,
            &[],
        );
        assert_eq!(way, Some(Vec::new()));
    }

    #[test]
    fn a_wall_between_is_walked_round_its_nearer_end() {
        let w = walled(&[]);
        let (from, to) = (Vec3::new(-3.0, 0.0, 6.0), Vec3::new(3.0, 0.0, 6.0));
        let way = find(&w, from, to, &Grid::CREATURE, &[]).expect("a way round");
        assert!(!way.is_empty());
        // Round the south end (z 10), the nearer: past it, then back.
        assert!(way.iter().any(|p| p.z > 10.0), "{way:?}");
        assert!(way.iter().all(|p| p.z > 0.0), "the nearer end: {way:?}");
        let last = *way.last().unwrap();
        assert!(
            walkable_line(&w, last, to, &Grid::CREATURE, &[]),
            "{last} sees {to}"
        );
        // Each leg a straight walk, none through the wall.
        let mut at = from;
        for p in &way {
            assert!(
                walkable_line(&w, at, *p, &Grid::CREATURE, &[]),
                "{at} to {p}"
            );
            at = *p;
        }
        let l = length(from, &way) + last.distance(to);
        assert!(l < 16.0, "pulled tight: {l} m");
        assert!(way.len() <= 3, "a leg to the end, one past it: {way:?}");
    }

    #[test]
    fn a_shut_gate_is_walked_round_and_an_open_one_through() {
        // A gap in the wall at z 0..2, a gate's body in it.
        let gate = block(
            9,
            BodyKind::Kinematic,
            Vec3::new(-0.5, 0.0, -1.0),
            Vec3::new(0.5, 3.0, 1.0),
        );
        let w = {
            let b = [
                block(
                    1,
                    BodyKind::Static,
                    Vec3::new(-30.0, -1.0, -30.0),
                    Vec3::new(30.0, 0.0, 30.0),
                ),
                block(
                    2,
                    BodyKind::Static,
                    Vec3::new(-0.5, 0.0, -20.0),
                    Vec3::new(0.5, 3.0, -1.0),
                ),
                block(
                    3,
                    BodyKind::Static,
                    Vec3::new(-0.5, 0.0, 1.0),
                    Vec3::new(0.5, 3.0, 20.0),
                ),
                gate,
            ];
            ParryWorld::new(&b).unwrap()
        };
        let (from, to) = (Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0));
        let shut = find(&w, from, to, &Grid::CREATURE, &[]).expect("round an end");
        assert!(
            shut.iter().any(|p| p.z.abs() > 20.0),
            "round an end: {shut:?}"
        );
        let open = find(&w, from, to, &Grid::CREATURE, &[BodyId(9)]).expect("through");
        assert!(
            open.iter().all(|p| p.z.abs() < 2.0),
            "through the gap: {open:?}"
        );
    }

    #[test]
    fn a_slit_narrower_than_it_is_walked_round() {
        // A 0.5 m slit in the wall at z 3, under twice its clearance; he
        // stands across the wall at z -3. (A slit on the straight line
        // itself reads as a line it walks: the lines are rays, so there it
        // stands pressed as before.)
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(30.0, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, -10.0),
                Vec3::new(0.5, 3.0, 2.75),
            ),
            block(
                3,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, 3.25),
                Vec3::new(0.5, 3.0, 10.0),
            ),
        ])
        .unwrap();
        let (from, to) = (Vec3::new(-3.0, 0.0, -3.0), Vec3::new(3.0, 0.0, -3.0));
        let way = find(&w, from, to, &Grid::CREATURE, &[]).expect("round an end");
        assert!(
            way.iter().any(|p| p.z < -10.0),
            "round the near end, not through the slit: {way:?}"
        );
    }

    #[test]
    fn a_hero_over_a_crack_between_two_floors_is_reached() {
        // Two floors meet at x 3 with a 0.2 m crack he stands over; the
        // wall of `walled` between.
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(2.9, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(3.1, -1.0, -30.0),
                Vec3::new(30.0, 0.0, 30.0),
            ),
            block(
                3,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, -10.0),
                Vec3::new(0.5, 3.0, 10.0),
            ),
        ])
        .unwrap();
        let (from, to) = (Vec3::new(-3.0, 0.0, 6.0), Vec3::new(3.0, 0.0, 6.0));
        let way = find(&w, from, to, &Grid::CREATURE, &[]).expect("round to him");
        assert!(way.iter().any(|p| p.z > 10.0), "{way:?}");
    }

    #[test]
    fn no_way_up_a_step_higher_than_it_walks() {
        // He stands on a 0.55 m step past x 0, a wall along it but for
        // the step's front.
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(30.0, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(0.0, 0.0, -30.0),
                Vec3::new(30.0, 0.55, 30.0),
            ),
        ])
        .unwrap();
        let way = find(
            &w,
            Vec3::new(-4.0, 0.0, 0.0),
            Vec3::new(4.0, 0.55, 0.0),
            &Grid::CREATURE,
            &[],
        );
        assert_eq!(way, None);
    }

    #[test]
    fn no_way_off_a_ledge_it_couldnt_walk_down() {
        // He stands 3 m below, past the floor's edge at x 0.
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(0.0, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(0.0, -4.0, -30.0),
                Vec3::new(30.0, -3.0, 30.0),
            ),
        ])
        .unwrap();
        let way = find(
            &w,
            Vec3::new(-4.0, 0.0, 0.0),
            Vec3::new(4.0, -3.0, 0.0),
            &Grid::CREATURE,
            &[],
        );
        assert_eq!(way, None);
    }

    /// A search spread over steps finds the way it finds in one, and no
    /// step casts more than its budget and one cell's rays (the as-paths
    /// review: a whole search cost up to 105 ms in one step on 205).
    #[test]
    fn a_search_spread_over_steps_finds_the_same_way_within_each_steps_rays() {
        let w = walled(&[]);
        let (from, to) = (Vec3::new(-3.0, 0.0, 6.0), Vec3::new(3.0, 0.0, 6.0));
        let whole = find(&w, from, to, &Grid::CREATURE, &[]).expect("a way round");
        let mut search = Search::new(from, to, &Grid::CREATURE);
        let mut steps = 0;
        let way = loop {
            steps += 1;
            let mut budget = 200;
            match search.advance(&w, &Grid::CREATURE, &[], &mut budget) {
                Progress::Pending => assert_eq!(budget, 0, "pending only once spent"),
                Progress::Found(way) => break way,
                Progress::NoWay => panic!("no way after {steps} steps"),
            }
        };
        assert!(steps > 3, "spread over {steps} steps");
        assert_eq!(way, whole);
    }

    #[test]
    fn a_step_casts_its_budget_and_one_cell_at_most() {
        // A shut room: the search opens every cell within reach.
        let w = walled(&[
            block(
                3,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, -3.0),
                Vec3::new(6.0, 3.0, 3.0),
            ),
            block(
                4,
                BodyKind::Static,
                Vec3::new(10.0, 0.0, -3.0),
                Vec3::new(11.0, 3.0, 3.0),
            ),
            block(
                5,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, -4.0),
                Vec3::new(11.0, 3.0, -3.0),
            ),
            block(
                6,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, 3.0),
                Vec3::new(11.0, 3.0, 4.0),
            ),
        ]);
        let (from, to) = (Vec3::new(-4.0, 0.0, 0.0), Vec3::new(8.0, 0.0, 0.0));
        let grid = Grid::CREATURE;
        // A cell's rays: 8 neighbours' floor, line and 4 walls; then one
        // line to the point, a ray each half cell and its sight.
        let line = 2 + ((grid.reach + from.distance(to)) / (grid.cell * 0.5)).ceil() as u32;
        let cell = 8 * 6 + line;
        let mut search = Search::new(from, to, &grid);
        let mut steps = 0;
        loop {
            steps += 1;
            let counted = Counted {
                seam: &w,
                rays: std::cell::Cell::new(0),
            };
            let mut budget = RAYS_A_STEP;
            let p = search.advance(&counted, &grid, &[], &mut budget);
            let cast = counted.rays.get();
            assert!(cast <= RAYS_A_STEP + cell, "step {steps}: {cast} rays");
            assert_eq!(budget, RAYS_A_STEP.saturating_sub(cast));
            match p {
                Progress::Pending => continue,
                Progress::NoWay => break,
                Progress::Found(way) => panic!("into a shut room: {way:?}"),
            }
        }
        assert!(steps > 5, "{steps} steps");
    }

    #[test]
    fn a_shut_room_has_no_way_in() {
        let w = walled(&[
            block(
                3,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, -3.0),
                Vec3::new(6.0, 3.0, 3.0),
            ),
            block(
                4,
                BodyKind::Static,
                Vec3::new(10.0, 0.0, -3.0),
                Vec3::new(11.0, 3.0, 3.0),
            ),
            block(
                5,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, -4.0),
                Vec3::new(11.0, 3.0, -3.0),
            ),
            block(
                6,
                BodyKind::Static,
                Vec3::new(5.0, 0.0, 3.0),
                Vec3::new(11.0, 3.0, 4.0),
            ),
        ]);
        let way = find(
            &w,
            Vec3::new(-4.0, 0.0, 0.0),
            Vec3::new(8.0, 0.0, 0.0),
            &Grid::CREATURE,
            &[],
        );
        assert_eq!(way, None);
    }

    /// A 1.8 m gap in a wall: a hero's grid walks through it with no fit,
    /// and round the wall's end when his solid (a 1.2 m capsule) has to
    /// fit at each cell (openspec AV.10, `way_to`'s check for a Giant).
    #[test]
    fn a_gap_his_solid_doesnt_fit_is_walked_round_with_a_fit() {
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-40.0, -1.0, -40.0),
                Vec3::new(40.0, 0.0, 40.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, -20.0),
                Vec3::new(0.5, 3.0, -0.9),
            ),
            block(
                3,
                BodyKind::Static,
                Vec3::new(-0.5, 0.0, 0.9),
                Vec3::new(0.5, 3.0, 20.0),
            ),
        ])
        .unwrap();
        let (from, to) = (Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0));
        let open = find(&w, from, to, &Grid::HERO, &[]).expect("through the gap");
        assert!(open.iter().all(|p| p.z.abs() < 2.0), "{open:?}");
        let fit = Fit {
            shape: Shape::Capsule {
                radius: 1.2,
                half_segment: 0.6,
            },
            centre: Vec3::Y * 1.8,
            rotation: Quat::IDENTITY,
            lift: 0.1,
        };
        assert!(fit.fits(&w, Vec3::new(-4.0, 0.0, 0.0), &[]));
        assert!(!fit.fits(&w, Vec3::new(0.0, 0.0, 0.0), &[]), "in the gap");
        let round = find_fitting(&w, from, to, &Grid::HERO, fit, &[]).expect("round an end");
        assert!(round.iter().any(|p| p.z.abs() > 20.0), "{round:?}");
    }

    /// A hero's grid drops off a 3 m ledge a creature's won't (openspec
    /// AV.10).
    #[test]
    fn a_heros_grid_drops_off_a_ledge_a_creatures_wont() {
        let w = ParryWorld::new(&[
            block(
                1,
                BodyKind::Static,
                Vec3::new(-30.0, -1.0, -30.0),
                Vec3::new(0.0, 0.0, 30.0),
            ),
            block(
                2,
                BodyKind::Static,
                Vec3::new(0.0, -4.0, -30.0),
                Vec3::new(30.0, -3.0, 30.0),
            ),
        ])
        .unwrap();
        let (from, to) = (Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, -3.0, 0.0));
        assert_eq!(find(&w, from, to, &Grid::CREATURE, &[]), None);
        assert!(find(&w, from, to, &Grid::HERO, &[]).is_some());
    }
}
