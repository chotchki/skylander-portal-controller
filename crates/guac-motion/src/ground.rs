//! What the engine finds under the hero after it moves him (openspec AG.16;
//! hero-movement's Slopes, Steps and drops, He leans with the ground): the
//! ground finder, the support check, the snap and the lean.
//!
//! - The ground finder (ag-motion section 2, as read): a ray straight down
//!   from 0.1 m over a point, out to 160 m (its 2.5 m doubling past 100),
//!   else up from the point itself to 80 m (AG.70: its upward segments
//!   start at the point's own height); a normal pointing down is flipped.
//!   As the edge probe's search its rays meet a convex solid with its
//!   convex radius, square-edged ([`find_seeing`]). Its point is what the
//!   script's 0.4 ft band and the snap measure from.
//! - The support check: the contact planes within [`SUPPORT_GAP`] of his
//!   shape facing up at all (n.y > 0.08, as read) summed into a surface
//!   normal, supported when that's within 45° of up (AG.39: the cliff's faces
//!   held him to 44.92° and not from 45.04°), or when they pin a probe
//!   straight down (a crease of two steep faces, as read); or when those
//!   facing up past [`GROUND_FACING`] alone sum within 45° (AS.229: a railing
//!   leaning back beside the hub's stairs no longer tips the stairs past 45°,
//!   and takes no ground away).
//! - The snap (AG.9, AG.70): on the ground, a pivot under the ground's
//!   point is set 0.01 m over it, and one 0.01-0.375 m over it is too on a
//!   frame his lean turns ([`crate::hero`]: the post-step runs it inside
//!   the lean's branch). That's why he rides 10 mm above a slope once set
//!   there and 5 mm on level ground, and is put back down from 189 mm in
//!   one frame where the ground under him changes.
//! - The lean (AG.9, AG.71): his up axis turns toward the ground's normal,
//!   or straight up off the ground, at 120°/s until it's within the
//!   post-step's 0.99996 of it (0.5125°).
//!
//! Hypotheses: the support's reach, [`SUPPORT_GAP`], the read probe's travel
//! at 1 m/s over 1/60 s: stepped a frame at a time from AG.38's 19,308
//! records, 8 mm calls 1,089 supported records unsupported, 1/60 m 165 and
//! 25 mm 143, the 93 without support called so at each, since the frames he
//! loses it nearer are the airborne test's ([`crate::hero`]), AG.9's gate's
//! 14.5 mm among them; the snap's 0.375 m past the 189 mm seen; that the
//! lean turns over the frame's own step; the ground finder's up-cast, read,
//! and seen only through the edge probe (AG.39's cliff foot).

use crate::seam::{BodyId, ContactPlane, PhysicsSeam, Pose, Quat, RayHit, Shape, Vec3};
use crate::solve::{Limit, solve};

/// cos 45°: the steepest ground that holds him.
pub const MAX_SLOPE_COS: f32 = core::f32::consts::FRAC_1_SQRT_2;
/// How far a plane may be from his shape (past its skin) and still hold him
/// up, metres (a hypothesis, the module's).
pub const SUPPORT_GAP: f32 = 1.0 / 60.0;
/// Planes facing up less than this don't count toward support at all (as
/// read: the original's check counts those past it).
const SUPPORT_FACING: f32 = 0.08;
/// Planes facing up past this (72.5° off up) sum into a second normal that
/// holds him within 45° too, the sums standing in for the original's probe
/// (stand-in ledger: `support-facing`), which solves a probe straight down
/// against every plane and holds him unless it slides steeper than 45°. A
/// hypothesis (openspec AS.229): a railing leaning 13° off upright (n.y
/// 0.226) rubbed by Tree Rex's capsule on the hub's stairs (a 31° slope)
/// tipped the sum of both to 47° and slid him back down. In AG.39's falls,
/// walkable ground beside a face of 74-84° he touches held him on 14 of 16
/// records, the ground's sum calling those 14 and the sum of both 2; more
/// than 5 mm inside the face he was let go on all 8, which the sum of both
/// calls on 7 and this rule on none.
pub const GROUND_FACING: f32 = 0.3;
/// Where the snap sets him, and how far it reaches.
pub const SNAP_HEIGHT: f32 = 0.01;
pub const SNAP_REACH: f32 = 0.375;

/// How far down the ground finder's ray looks, metres (ag-motion section 2,
/// as read): past it the finder misses and leaves its ground far under.
pub const FINDER_REACH: f32 = 160.0;
/// His lean's rate, degrees a second.
pub const LEAN_RATE: f32 = 120.0;
/// Within this (degrees) his lean counts as settled on a slope, so the push
/// tilts along it (AG.38's split, [`crate::walk`]).
pub const LEAN_SETTLED: f32 = 0.5;
/// The post-step's own test, as read (0.99996, 0.5125°): his up axis this
/// near where it's turning doesn't turn.
pub const LEAN_STILL_COS: f32 = 0.99996;

/// Where the ground finder's ray met a surface, and that surface's normal
/// turned to face up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ground {
    pub point: Vec3,
    pub normal: Vec3,
}

/// The first surface along a ray as the original's rays see one: a ray
/// starting inside a convex solid reports nothing from it (as read of
/// Havok's convex rays, a hypothesis), where the seam reports where it
/// leaves, its normal facing back along the ray as a front face's would
/// (parry's non-solid ray), so the tell is the ray's start overlapping the
/// body it hit; the ray goes on from where it left. A mesh triangle's back
/// is a hit either way. Each convex solid as the world holds it; the edge
/// probe's search sees one with its convex radius ([`ray_seeing`]).
pub fn ray(
    seam: &dyn PhysicsSeam,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    exclude: &[BodyId],
) -> Option<RayHit> {
    ray_seeing(seam, origin, direction, max_distance, 0.0, exclude)
}

/// [`ray`] seeing each convex solid `grow` larger than the world holds it,
/// square-edged ([`PhysicsSeam::ray_grown`]): with [`MESH_RADIUS`](crate::solid::MESH_RADIUS) the
/// original's rays meet a solid with its convex radius, as the edge probe's
/// search does (AG.70: under the gate's door it passes to within 1.7 mm of
/// the box's face with its radius, 5 cm out from the box the world holds),
/// the tell of a start inside it its radius too.
pub fn ray_seeing(
    seam: &dyn PhysicsSeam,
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    grow: f32,
    exclude: &[BodyId],
) -> Option<RayHit> {
    let dir = direction.try_normalize()?;
    let mut travelled = 0.0;
    for _ in 0..8 {
        let from = origin + dir * travelled;
        let reach = max_distance - travelled;
        let hit = if grow > 0.0 {
            seam.ray_grown(from, dir, reach, grow, exclude)
        } else {
            seam.ray(from, dir, reach, exclude)
        }?;
        let inside = hit.triangle.is_none()
            && seam
                .overlaps(
                    &Shape::Sphere {
                        radius: grow + POINT,
                    },
                    Pose::at(from),
                    exclude,
                )
                .contains(&hit.body);
        if !inside {
            return Some(RayHit {
                distance: travelled + hit.distance,
                ..hit
            });
        }
        travelled += hit.distance + LEAVE_STEP;
        if travelled >= max_distance {
            return None;
        }
    }
    None
}

/// A point, as a sphere the seam can overlap, metres.
const POINT: f32 = 1.0e-5;
/// How far past where a ray left a convex solid it goes on from, metres.
const LEAVE_STEP: f32 = 1.0e-4;

/// The ground under (or over) `at`, the ground finder's way: down from
/// 0.1 m over it, then up from `at` itself (as read: its upward segments
/// start at the point's own height; AG.70, the probe passing under the
/// gate's door, whose box with its radius hangs 3-7 cm over the point and
/// 3 cm under the down ray's start).
pub fn find(seam: &dyn PhysicsSeam, at: Vec3, exclude: &[BodyId]) -> Option<Ground> {
    find_seeing(seam, at, 0.0, exclude)
}

/// [`find`] with its rays seeing each convex solid `grow` larger
/// ([`ray_seeing`]): the edge probe's search, with [`MESH_RADIUS`](crate::solid::MESH_RADIUS).
pub fn find_seeing(
    seam: &dyn PhysicsSeam,
    at: Vec3,
    grow: f32,
    exclude: &[BodyId],
) -> Option<Ground> {
    let hit = ray_seeing(
        seam,
        at + Vec3::Y * 0.1,
        Vec3::NEG_Y,
        FINDER_REACH,
        grow,
        exclude,
    )
    .or_else(|| ray_seeing(seam, at, Vec3::Y, 80.0, grow, exclude))?;
    let normal = if hit.normal.y < -0.05 {
        -hit.normal
    } else {
        hit.normal
    };
    Some(Ground {
        point: hit.point,
        normal,
    })
}

/// The support check over the planes at his shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Support {
    pub supported: bool,
    /// The summed normal of the planes counted as ground (facing up past
    /// [`GROUND_FACING`]), when any is in reach.
    pub surface: Option<Vec3>,
}

pub fn support(planes: &[ContactPlane]) -> Support {
    let up: Vec<&ContactPlane> = planes
        .iter()
        .filter(|p| p.distance <= SUPPORT_GAP && p.normal.y > SUPPORT_FACING)
        .collect();
    let summed = |ground: f32| {
        let sum: Vec3 = up
            .iter()
            .filter(|p| p.normal.y > ground)
            .map(|p| p.normal)
            .sum();
        (sum.length() > 1e-6).then(|| sum.normalize())
    };
    let holds = |n: Option<Vec3>| n.is_some_and(|n| n.y >= MAX_SLOPE_COS);
    let surface = summed(GROUND_FACING);
    // A face leaning back takes no ground away: every plane facing up holds
    // him as before, or the ground's alone does.
    let steep_enough = holds(surface) || holds(summed(SUPPORT_FACING));
    let pinned = up.len() > 1 && {
        let limits: Vec<Limit> = up
            .iter()
            .map(|p| Limit {
                normal: p.normal,
                min: 0.0,
            })
            .collect();
        solve(Vec3::NEG_Y, &limits).length_squared() < 1e-3
    };
    Support {
        supported: steep_enough || pinned,
        surface,
    }
}

/// The snap: the height to set his pivot at over the ground's point, if it
/// moves him.
pub fn snap(height: f32) -> Option<f32> {
    ((height > SNAP_HEIGHT && height < SNAP_REACH) || height < 0.0).then_some(SNAP_HEIGHT)
}

/// Degrees, the unit the lean and the slope thresholds are written in.
pub fn angle(a: Vec3, b: Vec3) -> f32 {
    a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
}

/// His up axis turned toward `target` by at most 120°/s over `step`, or
/// `None` when it's within [`LEAN_STILL_COS`] of it and stays put.
pub fn lean(up: Vec3, target: Vec3, step: f32) -> Option<Vec3> {
    if up.dot(target) >= LEAN_STILL_COS {
        return None;
    }
    let gap = angle(up, target);
    let turn = (LEAN_RATE * step).min(gap) / gap;
    Some((Quat::IDENTITY.slerp(Quat::from_rotation_arc(up, target), turn) * up).normalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parry::ParryWorld;
    use crate::seam::{Body, BodyKind, Collider, Mesh, Pose};
    use crate::solid::MESH_RADIUS;
    use std::sync::Arc;

    fn plane(normal: Vec3, distance: f32) -> ContactPlane {
        ContactPlane {
            body: BodyId(1),
            triangle: Some(0),
            material: Some(1),
            normal: normal.normalize(),
            point: Vec3::ZERO,
            distance,
        }
    }

    fn face(degrees: f32) -> Vec3 {
        let a = degrees.to_radians();
        Vec3::new(a.sin(), a.cos(), 0.0)
    }

    /// The cliff under the ledge route: 44.92° holds him, 45.04° doesn't.
    #[test]
    fn ground_to_45_holds_him() {
        assert!(support(&[plane(face(44.92), 0.0)]).supported);
        assert!(!support(&[plane(face(45.04), 0.0)]).supported);
        assert!(!support(&[plane(face(50.0), 0.0)]).supported);
        // Out of reach, level ground holds nothing up.
        assert!(!support(&[plane(Vec3::Y, SUPPORT_GAP + 1e-3)]).supported);
        assert!(support(&[plane(Vec3::Y, SUPPORT_GAP)]).supported);
        // AS.229: the hub's stairs (a 31° slope) with a railing 13° off
        // upright touching, as Tree Rex's step logged them: the railing is
        // no ground, and the sum stays the stairs'.
        let stairs = Vec3::new(0.0002, 0.8585, -0.5128);
        let railing = Vec3::new(-0.9645, 0.2264, -0.1358);
        assert!(support(&[plane(stairs, 0.0), plane(railing, 0.0)]).supported);
        assert!(!support(&[plane(railing, 0.0)]).supported);
        // A crease of two 60° faces pins him, and one of two faces leaning
        // back 75° does too, though neither is ground; and two creatures'
        // bodies against his sides by chapter 1's first fight, each touching
        // him 75° off up, their crease falling away at 29° (as a walker's
        // step logged them, the review's), hold him as before: a face
        // leaning back takes no ground away.
        assert!(support(&[plane(face(60.0), 0.0), plane(face(-60.0), 0.0)]).supported);
        assert!(support(&[plane(face(75.0), 0.0), plane(face(-75.0), 0.0)]).supported);
        assert!(!support(&[plane(face(75.0), 0.0)]).supported);
        let creature_a = Vec3::new(0.7066, 0.2538, -0.6606);
        let creature_b = Vec3::new(-0.8670, 0.2540, 0.4288);
        assert!(support(&[plane(creature_a, 0.0), plane(creature_b, 0.0)]).supported);
    }

    /// Snapped back down: from 189 mm, and from 11 mm, to 10; at 5 mm, left.
    #[test]
    fn the_snap_sets_him_10_mm_up() {
        assert_eq!(snap(0.189), Some(0.01));
        assert_eq!(snap(0.011), Some(0.01));
        assert_eq!(snap(0.005), None);
        assert_eq!(snap(-0.002), Some(0.01));
        assert_eq!(snap(0.4), None);
    }

    /// He leans with the ground: 2° a frame at 1/60 s toward 11.3° from
    /// 3.5°, left within half a degree.
    #[test]
    fn the_lean_turns_at_120_a_second() {
        let (from, to) = (face(3.5), face(11.3));
        let mut up = from;
        let mut turns = Vec::new();
        for _ in 0..6 {
            let next = lean(up, to, 1.0 / 60.0).unwrap_or(up);
            turns.push(angle(up, next));
            up = next;
        }
        assert!((turns[0] - 2.0).abs() < 1e-3 && (turns[2] - 2.0).abs() < 1e-3);
        assert!(angle(up, to) <= LEAN_SETTLED, "{}", angle(up, to));
        assert_eq!(lean(face(1.0), face(1.4), 1.0 / 60.0), None);
        // The read cosine's 0.5125°: 0.51° stays put, 0.52° turns.
        assert_eq!(lean(face(0.0), face(0.51), 1.0 / 60.0), None);
        assert!(lean(face(0.0), face(0.52), 1.0 / 60.0).is_some());
    }

    #[test]
    fn the_ground_finder_looks_down_then_up() {
        let floor = Mesh::new(
            vec![
                Vec3::new(-5.0, 2.0, -5.0),
                Vec3::new(-5.0, 2.0, 5.0),
                Vec3::new(5.0, 2.0, 5.0),
                Vec3::new(5.0, 2.0, -5.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
            vec![1, 1],
        )
        .unwrap();
        let world = ParryWorld::new(&[Body {
            id: BodyId(1),
            kind: BodyKind::Static,
            pose: Pose::IDENTITY,
            collider: Collider::Mesh(Arc::new(floor)),
        }])
        .unwrap();
        let above = find(&world, Vec3::new(0.0, 3.0, 0.0), &[]).unwrap();
        assert!((above.point.y - 2.0).abs() < 1e-5 && above.normal.y > 0.99);
        // Under the floor nothing's below: it finds the floor above, its
        // normal turned up.
        let under = find(&world, Vec3::new(0.0, -1.0, 0.0), &[]).unwrap();
        assert!((under.point.y - 2.0).abs() < 1e-5 && under.normal.y > 0.99);
        assert!(find(&world, Vec3::new(20.0, 3.0, 0.0), &[]).is_none());
    }

    /// From inside a convex solid the finder sees through it: a box around
    /// the point over a floor gives the floor, not the box's underside.
    #[test]
    fn a_ray_from_inside_a_convex_goes_on_through_it() {
        let floor = Mesh::new(
            vec![
                Vec3::new(-5.0, 0.0, -5.0),
                Vec3::new(-5.0, 0.0, 5.0),
                Vec3::new(5.0, 0.0, 5.0),
                Vec3::new(5.0, 0.0, -5.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
            vec![1, 1],
        )
        .unwrap();
        let world = ParryWorld::new(&[
            Body {
                id: BodyId(1),
                kind: BodyKind::Static,
                pose: Pose::IDENTITY,
                collider: Collider::Mesh(Arc::new(floor)),
            },
            Body {
                id: BodyId(2),
                kind: BodyKind::Kinematic,
                pose: Pose::at(Vec3::new(0.0, 2.0, 0.0)),
                collider: Collider::Convex(Shape::Box {
                    half_extents: Vec3::splat(1.0),
                    margin: 0.0,
                }),
            },
        ])
        .unwrap();
        let at = Vec3::new(0.0, 2.0, 0.0);
        let raw = world
            .ray(at + Vec3::Y * 0.1, Vec3::NEG_Y, 160.0, &[])
            .unwrap();
        assert_eq!(raw.body, BodyId(2), "the seam reports the box's underside");
        assert!((raw.point.y - 1.0).abs() < 1e-5, "{raw:?}");
        let g = find(&world, at, &[]).unwrap();
        assert!(g.point.y.abs() < 1e-5 && g.normal.y > 0.99, "{g:?}");
        let hit = ray(&world, at + Vec3::Y * 0.1, Vec3::NEG_Y, 160.0, &[]).unwrap();
        assert_eq!(hit.body, BodyId(1));
        assert!((hit.distance - 2.1).abs() < 1e-3, "{hit:?}");
        // From above, the box's top is a hit as ever, and seen with its
        // radius (AG.70's probe) 0.05 m over the box the world holds.
        let top = find(&world, Vec3::new(0.0, 5.0, 0.0), &[]).unwrap();
        assert!((top.point.y - 3.0).abs() < 1e-5, "{top:?}");
        let top = find_seeing(&world, Vec3::new(0.0, 5.0, 0.0), MESH_RADIUS, &[]).unwrap();
        assert!((top.point.y - 3.05).abs() < 1e-5, "{top:?}");
    }

    /// The finder's search up starts at the point itself, its search down
    /// 0.1 m over it (AG.70: the edge probe under the gate's door). A box
    /// hanging over the open side of an edge, its bottom with its radius
    /// 0.07 m over the point: down from inside that radius nothing counts
    /// and nothing's below, up from the point the box's bottom is found. A
    /// millimetre past the box's side with its radius, nothing is.
    #[test]
    fn the_search_up_starts_at_the_point() {
        let world = ParryWorld::new(&[Body {
            id: BodyId(2),
            kind: BodyKind::Kinematic,
            pose: Pose::at(Vec3::new(0.0, 1.12, 0.0)),
            // The world holds it 0.05 m smaller than the original's box
            // with its radius, whose bottom is at 0.07 and side at x 1.
            collider: Collider::Convex(Shape::Box {
                half_extents: Vec3::new(0.95, 1.0, 0.95),
                margin: 0.0,
            }),
        }])
        .unwrap();
        let under = find_seeing(&world, Vec3::new(0.9, 0.0, 0.0), MESH_RADIUS, &[]).unwrap();
        assert!((under.point.y - 0.07).abs() < 1e-5, "{under:?}");
        assert!(under.normal.y > 0.99, "{under:?}");
        let past = find_seeing(&world, Vec3::new(1.001, 0.0, 0.0), MESH_RADIUS, &[]);
        assert_eq!(past, None);
    }
}
