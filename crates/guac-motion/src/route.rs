//! A creature's way round what stands between it and the point its `move
//! to` names (openspec AS.1543), when the straight way is blocked: the
//! original's engine routes it (the levels place `SmartPath_` hints at
//! corners and ramps that no script reads, each a lone polyline, no graph),
//! by a rule unread. Ours: A* over the walkable ground on a grid of cells,
//! each cell found by a ray down, a step between two cells only up or down
//! as far as the creature walks, never through a solid at knee height and
//! never past one closer than its clearance; the search ends at the first
//! cell that sees the point straight, and the way is pulled tight to the
//! cells it can walk between in a straight line. Stand-in ledger:
//! `creature-paths`.

use std::collections::{BinaryHeap, HashMap};

use crate::ground::{self, MAX_SLOPE_COS};
use crate::seam::{BodyId, PhysicsSeam, Vec3};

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

#[derive(PartialEq)]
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

/// The way from `from` (a creature standing on the ground) to `to` round
/// what stands between: the waypoints to walk to in turn, the last one a
/// place that sees `to`; none when no cell within reach sees it. Empty when
/// `from` walks straight to it.
pub fn find(
    seam: &dyn PhysicsSeam,
    from: Vec3,
    to: Vec3,
    grid: &Grid,
    exclude: &[BodyId],
) -> Option<Vec<Vec3>> {
    if walkable_line(seam, from, to, grid, exclude) {
        return Some(Vec::new());
    }
    let mut cells = vec![from];
    let mut parent = vec![0usize];
    let mut cost = vec![0.0f32];
    let mut seen = HashMap::from([(key(from, grid.cell), 0usize)]);
    let mut open = BinaryHeap::from([Open(from.distance(to), 0)]);
    let flat = |a: Vec3, b: Vec3| Vec3::new(a.x - b.x, 0.0, a.z - b.z).length();
    let mut end = None;
    while let Some(Open(_, at)) = open.pop() {
        let p = cells[at];
        if at != 0
            && (p.y - to.y).abs() < grid.step_up + grid.step_down + 1.0
            && sees(seam, p, to, grid, exclude)
            && walkable_line(seam, p, to, grid, exclude)
        {
            end = Some(at);
            break;
        }
        if cells.len() >= grid.cap {
            break;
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
            if seen.contains_key(&key(g, grid.cell)) {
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
            let c = cost[at] + p.distance(g);
            seen.insert(key(g, grid.cell), cells.len());
            cells.push(g);
            parent.push(at);
            cost.push(c);
            open.push(Open(c + g.distance(to), cells.len() - 1));
        }
    }
    let end = end?;
    let mut way = vec![cells[end]];
    let mut at = end;
    while at != 0 {
        at = parent[at];
        way.push(cells[at]);
    }
    way.reverse();
    Some(pulled(seam, &way, grid, exclude))
}

/// `way` (from its start) cut to the cells a creature walks between in a
/// straight line, the start left off.
fn pulled(seam: &dyn PhysicsSeam, way: &[Vec3], grid: &Grid, exclude: &[BodyId]) -> Vec<Vec3> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 1 < way.len() {
        let mut next = at + 1;
        for j in (at + 2..way.len()).rev() {
            if walkable_line(seam, way[at], way[j], grid, exclude) {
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
}
