//! The one-way rule's flood (openspec AS.3038), shared by `giants_one_way`
//! and the level tests that ride a pad only a fight wakes (AS.3042): the
//! walkable ground from a landing and what it says about the way out.
//!
//! A landing leaves when its flood comes back to where he left ([`Way::Back`]),
//! reaches the ground he joined the level on ([`Way::Joined`]), or holds
//! another running teleporter start or jump pad ([`Way::Exit`]), whose own
//! trip must then leave the same way ([`exit_ends`]). A flood that fills
//! [`CAP`] cells and reaches none of those is [`Way::Unclosed`]: big ground
//! nothing here proves joins the level (openspec AS.3110's reading).
//!
//! What the flood treats as passable: a brick wall whose script runs and
//! the bricks it lays, since a kid beats them; every other solid as the
//! world holds it with him stood at the landing.

use std::collections::{HashSet, VecDeque};

use guac_motion::seam::{BodyId, PhysicsSeam, Pose, Quat, Shape, Vec3};
use guac_motion::{edge, ground};

use guacamole::script_engine::Engine;

use super::{HERO_BODY, LEVEL, Run};

pub const TELEPORTER: &str = "/Teleporter.ai";
pub const JUMP_PAD: &str = "/PR_PvP_jumpPad.ai";
pub const WALL: &str = "/Brick_Wall_Spawner.ai";
pub const BRICK: &str = "C:/tfb/Content/Levels/Includes/GameElement_BrickWall/Scripts/brick.ai";
/// Bounds a flood's work: 20,000 m² of ground, five times the 4,000 the
/// suite once took as "open" by size alone.
pub const CAP: usize = 20_000;
/// Within this of where he left (across the ground, and up or down), the
/// flood has walked him back.
pub const BACK: f32 = 3.0;
/// A small hero's body as the flood stands it in a cell, from knee height
/// up (0.45-1.45 m), so a slope or a step under him doesn't count, a wall
/// does.
const BODY: Shape = Shape::Capsule {
    radius: 0.25,
    half_segment: 0.25,
};
const FOOT_GAP: f32 = 0.45;

#[derive(Debug, Clone, PartialEq)]
pub enum Way {
    /// The flood walked back to where he left.
    Back,
    /// The flood reached the ground he joined the level on.
    Joined,
    /// Another running start or pad to leave by; it passes only if that
    /// one's own trip leaves ([`exit_ends`]).
    Exit(String),
    /// The flood filled [`CAP`] cells and reached none of the above: ground
    /// nothing here shows joins the level. A failure unless excused.
    Unclosed(usize),
    /// The flood closed, but the stick on this heading walked him from the
    /// landing onto ground the launch point's own flood reaches.
    WalkedBack(f32),
    /// None of those: a one-way trip, with the flood's size.
    Stuck(usize),
    /// Never free of a scene to ride it: untested, so a failure.
    Held,
    /// Not ridden (a pad that didn't throw him there, a start with no end).
    Inert(&'static str),
    /// Its way on waits on what a kid's walk there does first, walked out
    /// by the named test.
    Walked(&'static str),
}

impl Way {
    /// Whether this way leaves on its own, with no other trip to follow.
    pub fn leaves(&self) -> bool {
        matches!(
            self,
            Way::Back | Way::Joined | Way::WalkedBack(_) | Way::Walked(_)
        )
    }
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

/// Whether a small hero stands at `at` clear of every solid (the bodies in
/// `through` aside): the rays alone miss a convex solid they start inside,
/// as the ground finder's do, so a cell inside a wall's box would count.
fn room(world: &dyn PhysicsSeam, at: Vec3, through: &[BodyId]) -> bool {
    let centre = at + Vec3::Y * (FOOT_GAP + 0.25 + 0.25);
    world
        .contacts(&BODY, Pose::new(centre, Quat::IDENTITY), 0.0, through)
        .is_empty()
}

/// The level's placements running `script` that it wakes (its own file,
/// state 4), by name, with each one's id.
pub fn running(run: &Run, script: &str) -> Vec<(String, i32)> {
    let wl = run.vm.config().whitelist.clone();
    let mut v: Vec<(String, i32)> = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.activity_state == 4)
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|s| s.ends_with(script) && wl.lists(&p.name, s))
        })
        .map(|p| (p.name.clone(), p.id))
        .collect();
    v.sort();
    v
}

/// Every running teleporter start (even id) and jump pad, where it stands.
pub fn exits(run: &Run) -> Vec<(String, Vec3)> {
    let mut v: Vec<(String, Vec3)> = running(run, TELEPORTER)
        .into_iter()
        .filter(|(_, id)| id % 2 == 0)
        .map(|(n, _)| {
            let at = run.at(&n);
            (n, at)
        })
        .collect();
    v.extend(running(run, JUMP_PAD).into_iter().map(|(n, _)| {
        let at = run.at(&n);
        (n, at)
    }));
    v
}

/// The bodies the flood walks through: each running brick wall's box and
/// each brick it laid whose script runs (`brick`, `brick2`).
pub fn beatable(run: &Run) -> Vec<BodyId> {
    let mut v = vec![HERO_BODY];
    for (name, _) in running(run, WALL) {
        let (h, _) = run.placed(&name);
        if let Some(b) = run.bench.body(h) {
            v.push(b);
        }
    }
    let wl = &run.vm.config().whitelist;
    for h in run.world.clones() {
        let name = run.world.name(h);
        if ["brick", "brick2"].contains(&name.as_str())
            && wl.lists(&name, BRICK)
            && run.world.actor(h).is_some_and(|a| !a.removed)
            && let Some(b) = run.bench.body(h)
        {
            v.push(b);
        }
    }
    v
}

pub fn key(p: Vec3) -> (i32, i32, i32) {
    (
        p.x.floor() as i32,
        (p.y / 1.5).floor() as i32,
        p.z.floor() as i32,
    )
}

/// The walkable ground from `from`: cells a metre across, a step up to
/// 0.7 m, a drop as far as the edge rule lets him step off (ground within
/// 225 ft, `guac_motion::edge::WALKABLE_RANGE`), never through a wall at
/// knee height, each cell one a small hero stands in ([`room`]), the bodies
/// in `through` aside; at most `cap` cells.
pub fn flood(run: &Run, from: Vec3, through: &[BodyId], cap: usize) -> Vec<Vec3> {
    let world = &run.bench.world;
    let start = ground::ray(world, from + Vec3::Y, Vec3::NEG_Y, 3.0, &[HERO_BODY])
        .map_or(from, |h| h.point);
    let mut seen: HashSet<(i32, i32, i32)> = HashSet::from([key(start)]);
    let mut cells = vec![start];
    let mut queue = VecDeque::from([start]);
    while let Some(p) = queue.pop_front() {
        if cells.len() >= cap {
            break;
        }
        for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let over = p + Vec3::new(dx, 0.7, dz);
            let Some(hit) = ground::ray(
                world,
                over,
                Vec3::NEG_Y,
                0.7 + edge::WALKABLE_RANGE,
                &[HERO_BODY],
            ) else {
                continue;
            };
            if hit.normal.y < 0.65 {
                continue;
            }
            let to = hit.point;
            let (a, b) = (
                p + Vec3::Y * 0.8,
                Vec3::new(to.x, to.y.max(p.y) + 0.8, to.z),
            );
            let d = b - a;
            if ground::ray(world, a, d, d.length(), through).is_some() || !room(world, to, through)
            {
                continue;
            }
            if seen.insert(key(to)) {
                cells.push(to);
                queue.push_back(to);
            }
        }
    }
    cells
}

/// The ground he joined on: the cells of the flood from where he stood
/// free after the join, by [`key`].
pub fn home(run: &Run, joined_at: Vec3) -> HashSet<(i32, i32, i32)> {
    flood(run, joined_at, &beatable(run), CAP)
        .into_iter()
        .map(key)
        .collect()
}

/// How `landed` leaves: back to `from`, onto the ground he joined on
/// (`home`), or by another running start or pad (`exits`, the one ridden
/// aside); else unclosed at the cap or stuck.
pub fn way_from(
    run: &Run,
    landed: Vec3,
    from: Vec3,
    pad: &str,
    exits: &[(String, Vec3)],
    home: &HashSet<(i32, i32, i32)>,
) -> Way {
    let cells = flood(run, landed, &beatable(run), CAP);
    if cells
        .iter()
        .any(|c| flat(*c, from) < BACK && (c.y - from.y).abs() < BACK)
    {
        return Way::Back;
    }
    if cells.iter().any(|c| home.contains(&key(*c))) {
        return Way::Joined;
    }
    for (name, at) in exits.iter().filter(|(n, _)| n != pad) {
        if cells
            .iter()
            .any(|c| flat(*c, *at) < 1.5 && (c.y - at.y).abs() < 2.0)
        {
            return Way::Exit(name.clone());
        }
    }
    if cells.len() >= CAP {
        return Way::Unclosed(cells.len());
    }
    Way::Stuck(cells.len())
}

/// Where an [`Way::Exit`] chain from `start` ends: the trips it passes
/// through in order, `Ok` when the last one [`Way::leaves`], `Err` when it
/// comes to a trip that doesn't (stuck, unclosed, held, inert, no trip of
/// that name) or round to one it passed other than `start` (a ring he can't
/// leave). Round to `start` itself is a way back: the ring ends at the
/// launch he left from.
pub fn exit_ends(ways: &[(String, Way)], start: &str) -> Result<Vec<String>, Vec<String>> {
    let mut chain = vec![start.to_string()];
    let mut at = start.to_string();
    loop {
        let Some((_, way)) = ways.iter().find(|(n, _)| *n == at) else {
            return Err(chain);
        };
        match way {
            w if w.leaves() => return Ok(chain),
            Way::Exit(next) => {
                // Round to the trip it started from: he rides back to that
                // trip's own launch, the ground he walked to it on.
                if *next == start {
                    chain.push(next.clone());
                    return Ok(chain);
                }
                if chain.contains(next) {
                    chain.push(next.clone());
                    return Err(chain);
                }
                chain.push(next.clone());
                at = next.clone();
            }
            _ => return Err(chain),
        }
    }
}
